use std::collections::{BTreeSet, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use roxmltree::{Document, Node};

use crate::model::{Config, ConfigDetails, Ide, Project, SourceUnit};

#[derive(Debug, Clone, Default)]
struct Additions {
    includes: Vec<PathBuf>,
    defines: Vec<String>,
    undefines: Vec<String>,
    preincludes: Vec<PathBuf>,
    misc_flags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceLanguage {
    C,
    Cpp,
}

pub fn discover_projects(workspace: &Path) -> (Vec<Project>, Vec<String>) {
    let workspace = normalize_lexical(workspace);
    let mut candidates = Vec::new();
    let mut warnings = Vec::new();
    let mut stack = vec![(workspace.clone(), 0usize)];

    while let Some((dir, depth)) = stack.pop() {
        if depth > 12 {
            continue;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) => {
                warnings.push(format!("{}: {error}", dir.display()));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    ".git"
                        | ".hg"
                        | ".svn"
                        | ".winc"
                        | "node_modules"
                        | "target"
                        | "build"
                        | "out"
                        | ".cache"
                        | "__pycache__"
                ) {
                    continue;
                }
                stack.push((path, depth + 1));
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            if let Some(kind) = project_kind(&path) {
                candidates.push((path, kind));
            }
        }
    }

    candidates.sort_by_key(|(path, _)| path.to_string_lossy().to_lowercase());
    let iar_toolkit = find_iar_toolkit_dir();
    let mut projects = Vec::new();
    for (path, kind) in candidates {
        match kind {
            Ide::Keil => match parse_keil_project(&path) {
                Ok(configs) => projects.push(Project {
                    ide: Ide::Keil,
                    path,
                    configs,
                    error: None,
                }),
                Err(error) => projects.push(Project {
                    ide: Ide::Keil,
                    path,
                    configs: Vec::new(),
                    error: Some(error),
                }),
            },
            Ide::Iar => match parse_iar_project(&path, iar_toolkit.as_deref()) {
                Ok(configs) => projects.push(Project {
                    ide: Ide::Iar,
                    path,
                    configs,
                    error: None,
                }),
                Err(error) => projects.push(Project {
                    ide: Ide::Iar,
                    path,
                    configs: Vec::new(),
                    error: Some(error),
                }),
            },
        }
    }
    (projects, warnings)
}

fn project_kind(path: &Path) -> Option<Ide> {
    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match extension.as_str() {
        "uvprojx" | "uvproj" => Some(Ide::Keil),
        "ewp" => Some(Ide::Iar),
        _ => None,
    }
}

pub fn parse_keil_project(path: &Path) -> Result<Vec<Config>, String> {
    let xml = read_xml_text(path)?;
    let document = Document::parse(&xml).map_err(|error| format!("XML parse error: {error}"))?;
    let project_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let keil_root = find_keil_root();
    let mut configs = Vec::new();

    for target in document
        .descendants()
        .filter(|node| node.is_element() && node.has_tag_name("Target"))
    {
        let Some(name) = child_text(target, "TargetName") else {
            continue;
        };
        let target_option = child(target, "TargetOption");
        let target_common = target_option.and_then(|node| child(node, "TargetCommonOption"));
        let device = target_common
            .and_then(|node| child_text(node, "Device"))
            .unwrap_or_default();
        let cpu_text = target_common
            .and_then(|node| child_text(node, "Cpu"))
            .unwrap_or_default();
        let cpu = parse_keil_cpu(&cpu_text);
        let is_armclang = child_text(target, "uAC6").as_deref() == Some("1");
        let raw_toolchain_version = child_text(target, "pArmCC")
            .or_else(|| child_text(target, "pCCUsed"))
            .unwrap_or_default();
        let toolchain_hint = raw_toolchain_version
            .split("::")
            .nth(2)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let compiler_version = parse_keil_version(&raw_toolchain_version)
            .unwrap_or(if is_armclang { 6160002 } else { 5060960 });
        let toolchain = if is_armclang { "ARMCLANG" } else { "ARMCC" }.to_string();

        let target_arm_ads = target_option.and_then(|node| child(node, "TargetArmAds"));
        let target_cads = target_arm_ads.and_then(|node| child(node, "Cads"));
        let target_additions = parse_keil_various(
            target_cads.and_then(|node| child(node, "VariousControls")),
            project_dir,
            None,
        );

        let target_enabled = target_option
            .and_then(|node| child(node, "CommonProperty"))
            .and_then(|node| child_text(node, "IncludeInBuild"))
            .and_then(|value| value.parse::<i32>().ok())
            .map(|value| value != 0)
            .unwrap_or(true);

        let mut details = ConfigDetails {
            includes: target_additions.includes.clone(),
            system_includes: keil_builtin_include_paths(
                keil_root.as_deref(),
                toolchain_hint,
                is_armclang,
            ),
            defines: target_additions.defines.clone(),
            undefines: target_additions.undefines.clone(),
            preincludes: target_additions.preincludes.clone(),
            misc_flags: target_additions.misc_flags.clone(),
            cpu,
            std_c: parse_keil_c_standard(target_cads, is_armclang),
            std_cpp: parse_keil_cpp_standard(target_cads, is_armclang),
            extra_macros: if is_armclang {
                vec![format!("__ARMCC_VERSION={compiler_version}")]
            } else {
                vec![
                    format!("__ARMCC_VERSION={compiler_version}"),
                    "__CC_ARM".to_string(),
                ]
            },
            sources: Vec::new(),
        };

        if let Some(groups) = child(target, "Groups") {
            for group in groups
                .children()
                .filter(|node| node.is_element() && node.has_tag_name("Group"))
            {
                let group_option = child(group, "GroupOption");
                let group_enabled = enabled_with_parent(
                    group_option
                        .and_then(|node| child(node, "CommonProperty"))
                        .and_then(|node| child_text(node, "IncludeInBuild"))
                        .and_then(|value| value.parse::<i32>().ok()),
                    target_enabled,
                );
                if !group_enabled {
                    continue;
                }

                let group_cads = group_option
                    .and_then(|node| child(node, "GroupArmAds"))
                    .and_then(|node| child(node, "Cads"));
                let group_additions = parse_keil_various(
                    group_cads.and_then(|node| child(node, "VariousControls")),
                    project_dir,
                    None,
                );
                let group_details = merge_into_details(&details, &group_additions);

                let files_nodes = group.children().find(|node| node.has_tag_name("Files"));
                let Some(files_nodes) = files_nodes else {
                    continue;
                };
                for file_node in files_nodes
                    .children()
                    .filter(|node| node.is_element() && node.has_tag_name("File"))
                {
                    let file_option = child(file_node, "FileOption");
                    let file_enabled = enabled_with_parent(
                        file_option
                            .and_then(|node| child(node, "CommonProperty"))
                            .and_then(|node| child_text(node, "IncludeInBuild"))
                            .and_then(|value| value.parse::<i32>().ok()),
                        group_enabled,
                    );
                    if !file_enabled {
                        continue;
                    }
                    let Some(file_path) = child_text(file_node, "FilePath") else {
                        continue;
                    };
                    let Some(source_path) = expand_path(&file_path, project_dir, None) else {
                        continue;
                    };
                    if source_language(&source_path).is_none() {
                        continue;
                    }
                    let file_cads = file_option
                        .and_then(|node| child(node, "FileArmAds"))
                        .and_then(|node| child(node, "Cads"));
                    let file_additions = parse_keil_various(
                        file_cads.and_then(|node| child(node, "VariousControls")),
                        project_dir,
                        None,
                    );
                    details.sources.push(SourceUnit {
                        file: source_path,
                        includes: merged_values(&group_details.includes, &file_additions.includes),
                        defines: merged_values(&group_details.defines, &file_additions.defines),
                        undefines: merged_values(
                            &group_details.undefines,
                            &file_additions.undefines,
                        ),
                        preincludes: merged_values(
                            &group_details.preincludes,
                            &file_additions.preincludes,
                        ),
                        misc_flags: merged_values(
                            &group_details.misc_flags,
                            &file_additions.misc_flags,
                        ),
                    });
                }
            }
        }

        let define_count = unique_count(&details.defines);
        let include_count =
            unique_path_count(&details.includes) + unique_path_count(&details.system_includes);
        let source_count = details.sources.len();
        configs.push(Config {
            name,
            toolchain,
            device,
            include_count,
            define_count,
            source_count,
            details,
        });
    }

    if configs.is_empty() {
        return Err("No Keil target was found in the project.".to_string());
    }
    Ok(configs)
}

pub fn parse_iar_project(path: &Path, iar_toolkit: Option<&Path>) -> Result<Vec<Config>, String> {
    let detected_toolkit = if iar_toolkit.is_none() {
        find_iar_toolkit_dir()
    } else {
        None
    };
    let iar_toolkit = iar_toolkit.or(detected_toolkit.as_deref());
    let xml = read_xml_text(path)?;
    let document = Document::parse(&xml).map_err(|error| format!("XML parse error: {error}"))?;
    let project_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let root = document.root_element();
    let mut configs = Vec::new();

    for config_node in root
        .children()
        .filter(|node| node.is_element() && node.has_tag_name("configuration"))
    {
        let Some(name) = child_text(config_node, "name") else {
            continue;
        };
        let toolchain = child(config_node, "toolchain")
            .and_then(|node| child_text(node, "name"))
            .unwrap_or_else(|| "ARM".to_string());
        let general = find_settings(config_node, "General");
        let compiler = find_settings(config_node, "ICCARM")
            .or_else(|| find_settings(config_node, "ICCRXV"))
            .ok_or_else(|| format!("Configuration '{name}' has no IAR C/C++ compiler settings."))?;

        let device = general
            .and_then(|node| {
                option_states(node, "OGChipSelectEditMenu")
                    .into_iter()
                    .next()
            })
            .map(|value| {
                value
                    .split('\t')
                    .next()
                    .unwrap_or(&value)
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();

        let mut additions = Additions::default();
        for raw in option_states(compiler, "CCDefines") {
            additions.defines.extend(split_define_list(&raw));
        }
        for raw in option_states(compiler, "CCIncludePath2") {
            for item in raw.split(';') {
                if let Some(expanded) = expand_path(item.trim(), project_dir, iar_toolkit) {
                    additions.includes.push(expanded);
                }
            }
        }
        for raw in option_states(compiler, "PreInclude") {
            for item in raw.split(';') {
                if let Some(expanded) = expand_path(item.trim(), project_dir, iar_toolkit) {
                    additions.preincludes.push(expanded);
                }
            }
        }
        if option_states(compiler, "IExtraOptionsCheck")
            .first()
            .is_some_and(|value| value.trim() == "1")
        {
            for raw in option_states(compiler, "IExtraOptions") {
                parse_misc_into(&raw, project_dir, iar_toolkit, &mut additions);
            }
        }

        let (std_c, std_cpp) = parse_iar_language(compiler);
        let mut details = ConfigDetails {
            includes: additions.includes,
            system_includes: iar_builtin_include_paths(iar_toolkit),
            defines: additions.defines,
            undefines: additions.undefines,
            preincludes: additions.preincludes,
            misc_flags: additions.misc_flags,
            cpu: None,
            std_c,
            std_cpp,
            extra_macros: vec!["__ICCARM__".to_string(), "__IAR_SYSTEMS_ICC__".to_string()],
            sources: Vec::new(),
        };

        for item in root.children().filter(|node| node.is_element()) {
            if item.has_tag_name("group") {
                collect_iar_group(item, &name, project_dir, iar_toolkit, &mut details.sources);
            } else if item.has_tag_name("file") {
                collect_iar_file(item, &name, project_dir, iar_toolkit, &mut details.sources);
            }
        }

        let define_count = unique_count(&details.defines);
        let include_count =
            unique_path_count(&details.includes) + unique_path_count(&details.system_includes);
        let source_count = details.sources.len();
        configs.push(Config {
            name,
            toolchain,
            device,
            include_count,
            define_count,
            source_count,
            details,
        });
    }

    if configs.is_empty() {
        return Err("No IAR configuration was found in the project.".to_string());
    }
    Ok(configs)
}

fn find_settings<'a, 'input>(config: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    config.children().find(|node| {
        node.has_tag_name("settings") && child_text(*node, "name").as_deref() == Some(name)
    })
}

fn option_states(settings: Node<'_, '_>, option_name: &str) -> Vec<String> {
    settings
        .descendants()
        .find(|node| {
            node.has_tag_name("option") && child_text(*node, "name").as_deref() == Some(option_name)
        })
        .map(|option| {
            option
                .children()
                .filter(|node| node.has_tag_name("state"))
                .filter_map(|node| node.text().map(str::trim).map(str::to_string))
                .filter(|value| !value.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn collect_iar_group(
    group: Node<'_, '_>,
    config_name: &str,
    project_dir: &Path,
    iar_toolkit: Option<&Path>,
    sources: &mut Vec<SourceUnit>,
) {
    if is_excluded(group, config_name) {
        return;
    }
    for child_node in group.children().filter(|node| node.is_element()) {
        if child_node.has_tag_name("group") {
            collect_iar_group(child_node, config_name, project_dir, iar_toolkit, sources);
        } else if child_node.has_tag_name("file") {
            collect_iar_file(child_node, config_name, project_dir, iar_toolkit, sources);
        }
    }
}

fn collect_iar_file(
    file: Node<'_, '_>,
    config_name: &str,
    project_dir: &Path,
    iar_toolkit: Option<&Path>,
    sources: &mut Vec<SourceUnit>,
) {
    if is_excluded(file, config_name) {
        return;
    }
    let Some(raw_name) = child_text(file, "name") else {
        return;
    };
    let Some(file_path) = expand_path(&raw_name, project_dir, iar_toolkit) else {
        return;
    };
    if source_language(&file_path).is_none() {
        return;
    }
    sources.push(SourceUnit {
        file: file_path,
        includes: Vec::new(),
        defines: Vec::new(),
        undefines: Vec::new(),
        preincludes: Vec::new(),
        misc_flags: Vec::new(),
    });
}

fn is_excluded(node: Node<'_, '_>, config_name: &str) -> bool {
    node.children()
        .find(|child_node| child_node.has_tag_name("excluded"))
        .is_some_and(|excluded| {
            excluded
                .children()
                .filter(|child_node| child_node.has_tag_name("configuration"))
                .filter_map(|child_node| child_node.text().map(str::trim))
                .any(|name| name == config_name)
        })
}

fn parse_iar_language(settings: Node<'_, '_>) -> (Option<String>, Option<String>) {
    let lang = option_states(settings, "IccLang")
        .into_iter()
        .next()
        .unwrap_or_default();
    let dialect = option_states(settings, "IccCDialect")
        .into_iter()
        .next()
        .unwrap_or_default();
    match lang.as_str() {
        "1" => (
            None,
            Some(
                match dialect.as_str() {
                    "2" => "c++17",
                    "3" => "c++20",
                    _ => "c++14",
                }
                .to_string(),
            ),
        ),
        _ => (
            Some(
                match dialect.as_str() {
                    "0" => "gnu99",
                    "2" => "c11",
                    "3" => "c17",
                    _ => "c99",
                }
                .to_string(),
            ),
            None,
        ),
    }
}

fn parse_keil_various(
    various: Option<Node<'_, '_>>,
    project_dir: &Path,
    iar_toolkit: Option<&Path>,
) -> Additions {
    let mut additions = Additions::default();
    let Some(various) = various else {
        return additions;
    };
    if let Some(raw) = child_text(various, "Define") {
        additions.defines.extend(split_define_list(&raw));
    }
    if let Some(raw) = child_text(various, "Undefine") {
        additions.undefines.extend(split_define_list(&raw));
    }
    if let Some(raw) = child_text(various, "IncludePath") {
        for item in raw.split(';') {
            if let Some(expanded) = expand_path(item.trim(), project_dir, iar_toolkit) {
                additions.includes.push(expanded);
            }
        }
    }
    if let Some(raw) = child_text(various, "MiscControls") {
        parse_misc_into(&raw, project_dir, iar_toolkit, &mut additions);
    }
    additions
}

fn parse_misc_into(
    raw: &str,
    project_dir: &Path,
    iar_toolkit: Option<&Path>,
    additions: &mut Additions,
) {
    let tokens = tokenize(raw, false, false);
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "-D" || token == "--define" {
            if let Some(value) = tokens.get(index + 1) {
                additions.defines.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(value) = token.strip_prefix("-D").filter(|value| !value.is_empty()) {
            additions.defines.push(value.to_string());
            index += 1;
            continue;
        } else if token == "-U" || token == "--undefine" {
            if let Some(value) = tokens.get(index + 1) {
                additions.undefines.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(value) = token.strip_prefix("-U").filter(|value| !value.is_empty()) {
            additions.undefines.push(value.to_string());
            index += 1;
            continue;
        } else if token == "-I" || token == "--include-path" {
            if let Some(value) = tokens.get(index + 1)
                && let Some(expanded) = expand_path(value, project_dir, iar_toolkit)
            {
                additions.includes.push(expanded);
                index += 2;
                continue;
            }
        } else if let Some(value) = token.strip_prefix("-I").filter(|value| !value.is_empty()) {
            if let Some(expanded) = expand_path(value, project_dir, iar_toolkit) {
                additions.includes.push(expanded);
            }
            index += 1;
            continue;
        } else if token == "-include" || token == "--preinclude" {
            if let Some(value) = tokens.get(index + 1)
                && let Some(expanded) = expand_path(value, project_dir, iar_toolkit)
            {
                additions.preincludes.push(expanded);
                index += 2;
                continue;
            }
        } else if let Some(value) = token
            .strip_prefix("--preinclude=")
            .filter(|value| !value.is_empty())
        {
            if let Some(expanded) = expand_path(value, project_dir, iar_toolkit) {
                additions.preincludes.push(expanded);
            }
            index += 1;
            continue;
        } else if is_safe_clang_flag(token) {
            additions.misc_flags.push(token.clone());
        }
        index += 1;
    }
}

fn is_safe_clang_flag(token: &str) -> bool {
    token.starts_with("-std=")
        || token.starts_with("-mcpu=")
        || token.starts_with("-mfpu=")
        || token.starts_with("-mfloat-abi=")
        || token == "-mthumb"
        || token == "-fshort-enums"
        || token == "-funsigned-char"
        || token == "-fsigned-char"
        || token == "-fno-rtti"
        || token == "-fno-exceptions"
        || token == "-fno-threadsafe-statics"
        || token == "-ffreestanding"
        || token == "-fno-builtin"
        || token.starts_with("-fpack-struct")
        || token.starts_with("-W")
        || token == "-w"
}

fn parse_keil_c_standard(cads: Option<Node<'_, '_>>, is_armclang: bool) -> Option<String> {
    let cads = cads?;
    if is_armclang {
        let value = child_text(cads, "v6Lang")?;
        return keil_v6_standard(&value, false);
    }
    if child_text(cads, "uC99").as_deref() == Some("1") {
        if child_text(cads, "uGnu").as_deref() == Some("1") {
            Some("gnu99".to_string())
        } else {
            Some("c99".to_string())
        }
    } else {
        None
    }
}

fn parse_keil_cpp_standard(cads: Option<Node<'_, '_>>, is_armclang: bool) -> Option<String> {
    if !is_armclang {
        return None;
    }
    let value = child_text(cads?, "v6LangP")?;
    keil_v6_standard(&value, true)
}

fn keil_v6_standard(value: &str, cpp: bool) -> Option<String> {
    let index = value.parse::<u32>().ok()?;
    let standard = match (cpp, index) {
        (false, 1) => "c90",
        (false, 2) => "gnu90",
        (false, 3) => "c99",
        (false, 4) => "gnu99",
        (false, 5) => "c11",
        (false, 6) => "gnu11",
        (false, 7) => "c17",
        (false, 8) => "gnu17",
        (true, 1) => "c++98",
        (true, 2) => "gnu++98",
        (true, 3) => "c++11",
        (true, 4) => "gnu++11",
        (true, 5) => "c++14",
        (true, 6) => "gnu++14",
        (true, 7) => "c++17",
        (true, 8) => "gnu++17",
        _ => return None,
    };
    Some(standard.to_string())
}

fn parse_keil_cpu(raw: &str) -> Option<String> {
    let start = raw.find("CPUTYPE(\"")? + "CPUTYPE(\"".len();
    let rest = &raw[start..];
    let end = rest.find('"')?;
    let cpu = rest[..end].trim().to_ascii_lowercase().replace('+', "plus");
    if cpu.is_empty() {
        None
    } else {
        Some(format!("-mcpu={cpu}"))
    }
}

fn parse_keil_version(raw: &str) -> Option<u64> {
    let prefix = raw.split("::").next()?.trim();
    prefix.parse::<u64>().ok()
}

fn merge_into_details(base: &ConfigDetails, additions: &Additions) -> Additions {
    Additions {
        includes: merged_values(&base.includes, &additions.includes),
        defines: merged_values(&base.defines, &additions.defines),
        undefines: merged_values(&base.undefines, &additions.undefines),
        preincludes: merged_values(&base.preincludes, &additions.preincludes),
        misc_flags: merged_values(&base.misc_flags, &additions.misc_flags),
    }
}

fn merged_values<T: Clone + Eq + std::hash::Hash>(base: &[T], extra: &[T]) -> Vec<T> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for value in base.iter().chain(extra.iter()) {
        if seen.insert(value.clone()) {
            result.push(value.clone());
        }
    }
    result
}

fn unique_count<T: Eq + std::hash::Hash>(values: &[T]) -> usize {
    values.iter().collect::<HashSet<_>>().len()
}

fn unique_path_count(values: &[PathBuf]) -> usize {
    values
        .iter()
        .map(|path| path.to_string_lossy().to_ascii_lowercase())
        .collect::<BTreeSet<_>>()
        .len()
}

fn enabled_with_parent(value: Option<i32>, parent: bool) -> bool {
    match value {
        Some(0) => false,
        Some(1) => true,
        _ => parent,
    }
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child_node| child_node.is_element() && child_node.has_tag_name(name))
}

fn child_text(node: Node<'_, '_>, name: &str) -> Option<String> {
    child(node, name)
        .and_then(|child_node| child_node.text())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn read_xml_text(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Failed to read {}: {error}", path.display()))?;
    if bytes.starts_with(&[0xff, 0xfe]) {
        let units = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect::<Vec<_>>();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        let units = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_be_bytes(*chunk))
            .collect::<Vec<_>>();
        return Ok(String::from_utf16_lossy(&units));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

pub(crate) fn split_define_list(raw: &str) -> Vec<String> {
    tokenize(raw, true, true)
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect()
}

fn tokenize(raw: &str, comma_delimiter: bool, preserve_quotes: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut chars = raw.chars().peekable();
    while let Some(character) = chars.next() {
        if let Some(active_quote) = quote {
            if character == '\\' && active_quote == '"' {
                if let Some(next) = chars.peek().copied()
                    && (next == '"' || next == '\\')
                {
                    current.push(chars.next().unwrap());
                    continue;
                }
                current.push(character);
            } else if character == active_quote {
                quote = None;
                if preserve_quotes {
                    current.push(character);
                }
            } else {
                current.push(character);
            }
            continue;
        }
        match character {
            '\\' => {
                if let Some(next) = chars.peek().copied()
                    && (next == '"' || next == '\'' || (comma_delimiter && next == ','))
                {
                    current.push(chars.next().unwrap());
                    continue;
                }
                current.push(character);
            }
            '"' | '\'' => {
                quote = Some(character);
                if preserve_quotes {
                    current.push(character);
                }
            }
            value if value.is_whitespace() || (comma_delimiter && value == ',') => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            value => current.push(value),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn source_language(path: &Path) -> Option<SourceLanguage> {
    let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match extension.as_str() {
        "c" => Some(SourceLanguage::C),
        "cc" | "cpp" | "cxx" | "c++" => Some(SourceLanguage::Cpp),
        _ => None,
    }
}

pub fn source_is_cpp(path: &Path) -> bool {
    matches!(source_language(path), Some(SourceLanguage::Cpp))
}

pub fn normalize_lexical(path: &Path) -> PathBuf {
    let absolute = path.is_absolute();
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(result.components().next_back(), Some(Component::Normal(_))) {
                    result.pop();
                } else if !absolute {
                    result.push(Component::ParentDir.as_os_str());
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

fn expand_path(raw: &str, project_dir: &Path, iar_toolkit: Option<&Path>) -> Option<PathBuf> {
    let mut value = raw.trim().trim_matches('"').trim().to_string();
    if value.is_empty() {
        return None;
    }
    let project_dir_text = project_dir.to_string_lossy();
    value = replace_ascii_case_insensitive(&value, "$PROJ_DIR$", &project_dir_text);
    if value.starts_with("$P\\") || value.starts_with("$P/") || value == "$P" {
        value = replace_ascii_case_insensitive(&value, "$P", &project_dir_text);
    }
    if contains_ascii_case_insensitive(&value, "$TOOLKIT_DIR$") {
        let toolkit_text = iar_toolkit?.to_string_lossy();
        value = replace_ascii_case_insensitive(&value, "$TOOLKIT_DIR$", &toolkit_text);
    }
    if value.starts_with('$') {
        return None;
    }
    let path = PathBuf::from(value.replace('/', std::path::MAIN_SEPARATOR_STR));
    let absolute = if path.is_absolute() {
        path
    } else {
        project_dir.join(path)
    };
    Some(normalize_lexical(&absolute))
}

fn find_iar_toolkit_dir() -> Option<PathBuf> {
    for key in ["IAR_ROOT", "EWARM_ROOT"] {
        if let Some(value) = env::var_os(key) {
            let path = PathBuf::from(value);
            if path.join("arm").join("inc").is_dir() {
                return Some(path.join("arm"));
            }
            if path.join("arm").is_dir() {
                return Some(path.join("arm"));
            }
        }
    }
    for base in [
        r"C:\Program Files\IAR Systems",
        r"C:\Program Files (x86)\IAR Systems",
    ] {
        let Ok(entries) = fs::read_dir(base) else {
            continue;
        };
        let mut candidates = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && path.file_name().is_some())
            .collect::<Vec<_>>();
        candidates.sort();
        for candidate in candidates {
            if candidate.join("arm").join("inc").is_dir() {
                return Some(candidate.join("arm"));
            }
        }
    }
    None
}

fn iar_builtin_include_paths(iar_toolkit: Option<&Path>) -> Vec<PathBuf> {
    let Some(toolkit) = iar_toolkit else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for candidate in [
        toolkit.join("inc"),
        toolkit.join("inc").join("c"),
        toolkit.join("inc").join("cpp"),
        toolkit.join("inc").join("libcpp"),
        toolkit.join("CMSIS").join("Core").join("Include"),
    ] {
        push_existing_dir(&mut paths, &candidate);
    }
    paths
}

fn find_keil_root() -> Option<PathBuf> {
    for key in ["KEIL_ROOT", "MDK_ROOT"] {
        if let Some(value) = env::var_os(key) {
            let path = PathBuf::from(value);
            if let Some(root) = normalize_keil_root(&path) {
                return Some(root);
            }
        }
    }
    for candidate in [
        r"C:\Keil_v5",
        r"C:\Keil",
        r"D:\Keil_v5",
        r"D:\Keil",
        r"C:\Program Files\Keil_v5",
        r"D:\Program Files\Keil_v5",
    ] {
        let path = PathBuf::from(candidate);
        if path.join("ARM").is_dir() {
            return Some(normalize_lexical(&path));
        }
    }
    if let Some(path_value) = env::var_os("PATH") {
        for directory in env::split_paths(&path_value) {
            for executable in ["UV4.exe", "UV4"] {
                let candidate = directory.join(executable);
                if candidate.is_file() {
                    return normalize_keil_root(&directory);
                }
            }
        }
    }
    None
}

fn normalize_keil_root(path: &Path) -> Option<PathBuf> {
    let path = normalize_lexical(path);
    let text = path.to_string_lossy();
    if text.starts_with("\\\\") || text.starts_with("//") {
        return None;
    }
    if path.join("ARM").is_dir() {
        return Some(path);
    }
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("UV4"))
        && let Some(parent) = path.parent()
        && parent.join("ARM").is_dir()
    {
        return Some(parent.to_path_buf());
    }
    None
}

pub(crate) fn keil_builtin_include_paths(
    keil_root: Option<&Path>,
    toolchain_hint: Option<&str>,
    is_armclang: bool,
) -> Vec<PathBuf> {
    let Some(root) = keil_root else {
        return Vec::new();
    };
    let arm_root = root.join("ARM");
    let mut paths = Vec::new();
    if is_armclang {
        let mut toolchain = toolchain_hint.and_then(|hint| {
            let cleaned = hint.trim().trim_matches('"').trim();
            let relative = Path::new(cleaned);
            if relative.is_absolute()
                || relative.components().any(|component| {
                    matches!(
                        component,
                        Component::Prefix(_) | Component::RootDir | Component::ParentDir
                    )
                })
            {
                return None;
            }
            let root_canonical = fs::canonicalize(&arm_root).ok()?;
            [arm_root.join(relative), root.join(relative)]
                .into_iter()
                .find(|candidate| {
                    candidate.is_dir()
                        && fs::canonicalize(candidate)
                            .is_ok_and(|canonical| canonical.starts_with(&root_canonical))
                })
        });
        if toolchain.is_none() {
            let default_toolchain = arm_root.join("ARMCLANG");
            if default_toolchain.is_dir() {
                toolchain = Some(default_toolchain);
            }
        }
        if let Some(toolchain) = toolchain {
            push_existing_dir(&mut paths, &toolchain.join("include"));
            push_existing_dir(&mut paths, &toolchain.join("include").join("libcxx"));
            let clang_lib = toolchain.join("lib").join("clang");
            if let Ok(entries) = fs::read_dir(&clang_lib) {
                let mut resource_dirs = entries
                    .flatten()
                    .map(|entry| entry.path().join("include"))
                    .filter(|path| path.is_dir())
                    .collect::<Vec<_>>();
                resource_dirs.sort();
                for resource_dir in resource_dirs {
                    push_existing_dir(&mut paths, &resource_dir);
                }
            }
        }
    } else {
        push_existing_dir(&mut paths, &arm_root.join("ARMCC").join("include"));
    }
    paths
}

fn push_existing_dir(paths: &mut Vec<PathBuf>, candidate: &Path) {
    if candidate.is_dir() {
        let normalized = normalize_lexical(candidate);
        if !paths.iter().any(|existing| {
            existing
                .to_string_lossy()
                .eq_ignore_ascii_case(&normalized.to_string_lossy())
        }) {
            paths.push(normalized);
        }
    }
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower_haystack = haystack.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut output = String::new();
    let mut cursor = 0usize;
    while let Some(relative) = lower_haystack[cursor..].find(&lower_needle) {
        let index = cursor + relative;
        output.push_str(&haystack[cursor..index]);
        output.push_str(replacement);
        cursor = index + needle.len();
    }
    output.push_str(&haystack[cursor..]);
    output
}
