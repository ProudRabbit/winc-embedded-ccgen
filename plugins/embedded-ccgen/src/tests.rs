use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::generator;
use crate::model::{Ide, PluginState};
use crate::parsers::{
    discover_projects, keil_builtin_include_paths, normalize_lexical, parse_iar_project,
    split_define_list,
};

fn fixture_workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/embedded-ccgen/project")
}

fn temporary_output(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "winc-embedded-ccgen-{name}-{}-{stamp}",
        std::process::id()
    ))
}

#[test]
fn normalizes_relative_parent_components() {
    let normalized = normalize_lexical(Path::new(r"..\..\work\verify"));
    assert_eq!(normalized, PathBuf::from(r"..\..\work\verify"));
}

#[test]
fn parses_and_generates_fixture_projects() {
    let workspace = fixture_workspace();
    let (projects, warnings) = discover_projects(&workspace);
    assert!(warnings.is_empty());
    assert_eq!(projects.len(), 2);

    let iar = projects
        .iter()
        .find(|project| project.ide == Ide::Iar)
        .unwrap();
    let debug = iar
        .configs
        .iter()
        .find(|config| config.name == "Debug")
        .unwrap();
    let release = iar
        .configs
        .iter()
        .find(|config| config.name == "Release")
        .unwrap();
    assert_eq!(debug.source_count, 3);
    assert_eq!(release.source_count, 3);
    assert_eq!(debug.define_count, 3);
    assert!(debug.include_count >= 2);

    let summary = generator::generate(&workspace, iar, debug, &mut PluginState::default()).unwrap();
    assert_eq!(summary.entries, 3);
    assert!(!workspace.join("compiler_command.json").exists());
    let generated: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&summary.database_path).unwrap()).unwrap();
    let entries = generated.as_array().unwrap();
    let cpp = entries
        .iter()
        .find(|entry| entry["file"].as_str().unwrap().ends_with("worker.cpp"))
        .unwrap();
    let arguments = cpp["arguments"].as_array().unwrap();
    assert_eq!(arguments[0], "clang++");
    assert!(arguments.iter().any(|value| value == "-D__ICCARM__"));
    assert!(arguments.iter().any(|value| value == "-DEXTRA_IAR=2"));
    assert!(arguments.iter().any(|value| value == "-fshort-enums"));

    let keil = projects
        .iter()
        .find(|project| project.ide == Ide::Keil)
        .unwrap();
    let keil_debug = keil
        .configs
        .iter()
        .find(|config| config.name == "Debug")
        .unwrap();
    assert_eq!(keil_debug.source_count, 2);
    assert_eq!(keil_debug.define_count, 2);
    assert!(keil_debug.include_count >= 2);

    for path in [
        summary.database_path,
        summary.clangd_path,
        summary.cache_path,
    ] {
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_dir_all(workspace.join(".winc"));
}

#[test]
fn adds_toolchain_system_includes() {
    let workspace = fixture_workspace();
    let iar_root = temporary_output("iar-toolkit");
    let iar_toolkit = iar_root.join("arm");
    for relative in ["inc/c", "inc/cpp", "inc/libcpp", "CMSIS/Core/Include"] {
        fs::create_dir_all(iar_toolkit.join(relative)).unwrap();
    }
    fs::write(iar_toolkit.join("inc/c/stdio.h"), b"").unwrap();

    let project_path = workspace.join("iar").join("IarDemo.ewp");
    let configs = parse_iar_project(&project_path, Some(&iar_toolkit)).unwrap();
    let project = crate::model::Project {
        ide: Ide::Iar,
        path: project_path,
        configs,
        error: None,
    };
    let debug = project
        .configs
        .iter()
        .find(|config| config.name == "Debug")
        .unwrap();
    assert!(
        debug
            .details
            .system_includes
            .iter()
            .any(|path| path.ends_with(Path::new("inc").join("c")))
    );

    let output = temporary_output("system-includes");
    let summary =
        generator::generate(&output, &project, debug, &mut PluginState::default()).unwrap();
    let generated: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&summary.database_path).unwrap()).unwrap();
    let arguments = generated[0]["arguments"].as_array().unwrap();
    let stdio_include = iar_toolkit.join("inc").join("c");
    assert!(arguments.windows(2).any(|pair| {
        pair[0] == "-isystem"
            && PathBuf::from(pair[1].as_str().unwrap_or_default()) == stdio_include
    }));
    let _ = fs::remove_dir_all(&output);
    let _ = fs::remove_dir_all(&iar_root);

    let keil_root = temporary_output("keil-root");
    let toolchain = keil_root.join("ARM").join("ARMCLANG6.16.2");
    for relative in ["include", "include/libcxx", "lib/clang/13.0.0/include"] {
        fs::create_dir_all(toolchain.join(relative)).unwrap();
    }
    let includes = keil_builtin_include_paths(Some(&keil_root), Some(r".\ARMCLANG6.16.2"), true);
    assert!(includes.iter().any(|path| path.ends_with("include")));
    assert!(includes.iter().any(|path| path.ends_with("libcxx")));
    assert!(
        includes
            .iter()
            .any(|path| path.ends_with(Path::new("clang").join("13.0.0").join("include")))
    );
    let unc_includes =
        keil_builtin_include_paths(Some(&keil_root), Some(r"\\host\share\ARMCLANG"), true);
    assert!(unc_includes.is_empty());
    let _ = fs::remove_dir_all(&keil_root);
}

#[test]
fn splits_escaped_string_defines() {
    assert_eq!(
        split_define_list(r#"VERSION=\"1.0\",USE_HAL,STM32F4"#),
        vec![r#"VERSION="1.0""#, "USE_HAL", "STM32F4"]
    );
}

#[test]
fn backs_up_foreign_outputs_once_and_preserves_existing_backups() {
    let workspace = fixture_workspace();
    let project_path = workspace.join("iar").join("IarDemo.ewp");
    let configs = parse_iar_project(&project_path, None).unwrap();
    let project = crate::model::Project {
        ide: Ide::Iar,
        path: project_path,
        configs,
        error: None,
    };
    let debug = project
        .configs
        .iter()
        .find(|config| config.name == "Debug")
        .unwrap();
    let release = project
        .configs
        .iter()
        .find(|config| config.name == "Release")
        .unwrap();

    let output = temporary_output("backups");
    fs::create_dir_all(&output).unwrap();
    fs::write(output.join("compile_commands.json"), b"cmake database").unwrap();
    let invalid_utf8 = [0xff, 0xfe, 0x00, 0x80];
    fs::write(output.join(".clangd"), invalid_utf8).unwrap();
    fs::write(output.join(".clangd.bak"), b"older backup").unwrap();

    let mut state = PluginState::default();
    let first = generator::generate(&output, &project, debug, &mut state).unwrap();
    assert_eq!(first.backups.len(), 2);
    assert_eq!(
        fs::read(output.join("compile_commands.json.bak")).unwrap(),
        b"cmake database"
    );
    assert_eq!(
        fs::read(output.join(".clangd.bak")).unwrap(),
        b"older backup"
    );
    assert_eq!(
        fs::read(output.join(".clangd.bak.1")).unwrap(),
        invalid_utf8
    );

    let second = generator::generate(&output, &project, release, &mut state).unwrap();
    assert!(second.backups.is_empty());
    let _ = fs::remove_dir_all(&output);
}
