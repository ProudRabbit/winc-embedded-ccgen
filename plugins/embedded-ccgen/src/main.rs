mod generator;
mod i18n;
mod model;
mod parsers;
#[cfg(test)]
mod tests;
mod ui;

use std::collections::HashSet;
use std::env;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::i18n::I18n;
use crate::model::{GenerationSummary, Ide, Project};
use crate::parsers::{discover_projects, normalize_lexical, parse_iar_project, parse_keil_project};
use crate::ui::{StatusKind, UiSnapshot, build_nodes};

const PAGE_ID: &str = "compile-db";
const PROGRAM_NAME: &str = "winc-embedded-ccgen";

fn read_message(input: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        let count = input.read_line(&mut line).ok()?;
        if count == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0u8; length?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn send(message: Value) {
    let mut message = message;
    message["jsonrpc"] = json!("2.0");
    let body = message.to_string();
    let mut output = io::stdout().lock();
    let _ = write!(output, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = output.flush();
}

fn notify(method: &str, params: Value) {
    send(json!({ "method": method, "params": params }));
}

struct App {
    i18n: I18n,
    workspace: Option<PathBuf>,
    remote_workspace: bool,
    projects: Vec<Project>,
    loaded: bool,
    selected_project: Option<usize>,
    selected_config: Option<usize>,
    persistent: model::PluginState,
    status_kind: StatusKind,
    status_text: String,
    last_result: Option<GenerationSummary>,
    pages: HashSet<u64>,
}

impl Default for App {
    fn default() -> Self {
        let i18n = I18n::load("en-US");
        let status_text = i18n.t("status.ready").to_string();
        Self {
            i18n,
            workspace: None,
            remote_workspace: false,
            projects: Vec::new(),
            loaded: false,
            selected_project: None,
            selected_config: None,
            persistent: model::PluginState::default(),
            status_kind: StatusKind::Info,
            status_text,
            last_result: None,
            pages: HashSet::new(),
        }
    }
}

impl App {
    fn set_status(&mut self, kind: StatusKind, text: impl Into<String>) {
        self.status_kind = kind;
        self.status_text = text.into();
    }

    fn set_workspace(&mut self, workspace_value: &Value) {
        self.projects.clear();
        self.loaded = false;
        self.selected_project = None;
        self.selected_config = None;
        self.last_result = None;
        self.remote_workspace = workspace_value
            .get("remote")
            .is_some_and(|value| !value.is_null());
        self.workspace = workspace_value
            .get("path")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(|value| normalize_lexical(Path::new(value)));

        if let Some(workspace) = &self.workspace {
            self.persistent = generator::load_state(workspace);
            self.set_status(StatusKind::Info, self.i18n.t("status.ready"));
        } else {
            self.persistent = model::PluginState::default();
            self.set_status(StatusKind::Info, self.i18n.t("no.workspace"));
        }
    }

    fn refresh(&mut self, user_initiated: bool) {
        let Some(workspace) = self.workspace.clone() else {
            self.set_status(StatusKind::Info, self.i18n.t("no.workspace"));
            return;
        };
        let (projects, warnings) = discover_projects(&workspace);
        self.projects = projects;
        self.loaded = true;

        self.selected_project = self
            .persistent
            .selected_project
            .as_ref()
            .and_then(|saved| {
                self.projects
                    .iter()
                    .position(|project| same_path(project.path.as_path(), Path::new(saved)))
            })
            .or_else(|| (!self.projects.is_empty()).then_some(0));
        self.restore_selected_config();

        if self.projects.is_empty() {
            self.set_status(StatusKind::Warning, self.i18n.t("no.projects"));
        } else if user_initiated {
            let text = self.i18n.format(
                "projects.found",
                &[("count", self.projects.len().to_string())],
            );
            if warnings.is_empty() {
                self.set_status(StatusKind::Info, text);
            } else {
                self.set_status(StatusKind::Warning, format!("{text} ({})", warnings.len()));
            }
        } else if let Some(project) = self.selected_project() {
            if let Some(error) = &project.error {
                let text = self
                    .i18n
                    .format("status.project_error", &[("error", error.clone())]);
                self.set_status(StatusKind::Error, text);
            } else {
                self.set_status(StatusKind::Info, self.i18n.t("status.ready"));
            }
        }
    }

    fn ensure_loaded(&mut self) {
        if !self.loaded && self.workspace.is_some() {
            self.refresh(false);
        }
    }

    fn restore_selected_config(&mut self) {
        let Some(project) = self.selected_project() else {
            self.selected_config = None;
            return;
        };
        let key = project.path.to_string_lossy().into_owned();
        let saved_target = self.persistent.selected_targets.get(&key);
        self.selected_config = saved_target
            .and_then(|target| {
                project
                    .configs
                    .iter()
                    .position(|config| &config.name == target)
            })
            .or_else(|| (!project.configs.is_empty()).then_some(0));
    }

    fn selected_project(&self) -> Option<&Project> {
        self.selected_project
            .and_then(|index| self.projects.get(index))
    }

    fn persist_selection(&mut self) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        let selection = self.selected_project().map(|project| {
            let key = project.path.to_string_lossy().into_owned();
            let target = self
                .selected_config
                .and_then(|index| project.configs.get(index))
                .map(|config| config.name.clone());
            (key, target)
        });
        if let Some((key, target)) = selection {
            self.persistent.selected_project = Some(key.clone());
            if let Some(target) = target {
                self.persistent.selected_targets.insert(key, target);
            }
        }
        if let Err(error) = generator::save_state(&workspace, &self.persistent) {
            eprintln!("{PROGRAM_NAME}: {error}");
        }
    }

    fn change_project(&mut self, index: usize) {
        if index >= self.projects.len() {
            return;
        }
        self.selected_project = Some(index);
        self.restore_selected_config();
        self.last_result = None;
        self.persist_selection();
    }

    fn change_target(&mut self, index: usize) {
        let valid = self
            .selected_project()
            .is_some_and(|project| index < project.configs.len());
        if !valid {
            return;
        }
        self.selected_config = Some(index);
        self.last_result = None;
        self.persist_selection();
    }

    fn generate_selected(&mut self) -> bool {
        self.ensure_loaded();
        let Some(workspace) = self.workspace.clone() else {
            self.set_status(StatusKind::Warning, self.i18n.t("no.workspace"));
            return false;
        };
        let Some(project) = self.selected_project().cloned() else {
            self.set_status(StatusKind::Warning, self.i18n.t("no.projects"));
            return false;
        };
        if let Some(error) = project.error.clone() {
            let text = self
                .i18n
                .format("status.project_error", &[("error", error)]);
            self.set_status(StatusKind::Error, text);
            return false;
        }
        let Some(config) = self
            .selected_config
            .and_then(|index| project.configs.get(index))
            .cloned()
        else {
            self.set_status(StatusKind::Warning, self.i18n.t("no.targets"));
            return false;
        };
        self.persist_selection();
        match generator::generate(&workspace, &project, &config, &mut self.persistent) {
            Ok(summary) => {
                let text = self.i18n.format(
                    "status.generated",
                    &[
                        ("files", summary.entries.to_string()),
                        (
                            "target",
                            format!("{} / {}", project.file_name(), config.name),
                        ),
                    ],
                );
                self.last_result = Some(summary);
                self.set_status(StatusKind::Success, text);
                true
            }
            Err(error) => {
                self.last_result = None;
                self.set_status(StatusKind::Error, error);
                false
            }
        }
    }

    fn render(&self, tab: u64) {
        let snapshot = UiSnapshot {
            i18n: &self.i18n,
            workspace: self.workspace.as_deref(),
            remote_workspace: self.remote_workspace,
            projects: &self.projects,
            selected_project: self.selected_project,
            selected_config: self.selected_config,
            auto_generate: self.persistent.auto_generate,
            status_kind: self.status_kind,
            status_text: &self.status_text,
            last_result: self.last_result.as_ref(),
        };
        let nodes = build_nodes(&snapshot);
        notify(
            "winc/render",
            json!({ "page": PAGE_ID, "tab": tab, "nodes": nodes }),
        );
    }

    fn render_all(&self) {
        for tab in &self.pages {
            self.render(*tab);
        }
    }

    fn generate_and_present(&mut self, tab: Option<u64>) -> bool {
        let success = self.generate_selected();
        if let Some(tab) = tab {
            self.render(tab);
        } else {
            self.render_all();
        }
        self.update_status_item();
        if success {
            let mut message = self.i18n.t("notice.generated");
            if let Some(summary) = &self.last_result
                && !summary.backups.is_empty()
            {
                let files = summary
                    .backups
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                message.push('\n');
                message.push_str(&self.i18n.format("notice.backups", &[("files", files)]));
            }
            notify("winc/notify", json!({ "message": message }));
        }
        success
    }

    fn update_status_item(&self) {
        let params = match (self.selected_project(), self.selected_config) {
            (Some(project), Some(config_index)) if !self.remote_workspace => {
                let Some(config) = project.configs.get(config_index) else {
                    notify(
                        "winc/setStatus",
                        json!({ "id": "project-info", "text": null }),
                    );
                    return;
                };
                let file_name = project.file_name();
                let stem = project
                    .path
                    .file_stem()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let target_suffix = if config.name == stem {
                    String::new()
                } else {
                    format!(" · {}", config.name)
                };
                let text = format!("{} · {}{}", project.ide.label(), file_name, target_suffix);
                let mut tooltip = vec![
                    format!("{}: {}", self.i18n.t("details.ide"), project.ide.label()),
                    format!(
                        "{}: {}",
                        self.i18n.t("details.project"),
                        project.path.display()
                    ),
                    format!("{}: {}", self.i18n.t("details.target"), config.name),
                    format!("{}: {}", self.i18n.t("details.toolchain"), config.toolchain),
                ];
                if !config.device.is_empty() {
                    tooltip.push(format!(
                        "{}: {}",
                        self.i18n.t("details.device"),
                        config.device
                    ));
                }
                json!({
                    "id": "project-info",
                    "text": text,
                    "tooltip": tooltip.join("\n")
                })
            }
            _ => json!({ "id": "project-info", "text": null }),
        };
        notify("winc/setStatus", params);
    }

    fn handle_notification(&mut self, method: &str, params: &Value) -> bool {
        let tab = params.get("tab").and_then(Value::as_u64);
        match method {
            "winc/exit" => return false,
            "winc/initialize" => {
                let locale = params
                    .get("locale")
                    .and_then(Value::as_str)
                    .unwrap_or("en-US");
                self.i18n = I18n::load(locale);
                self.set_workspace(params.get("workspace").unwrap_or(&Value::Null));
            }
            "winc/workspaceChanged" => {
                self.set_workspace(params);
                if self.workspace.is_some() {
                    self.ensure_loaded();
                }
                self.render_all();
                self.update_status_item();
            }
            "winc/pageOpened" => {
                if let Some(tab) = tab {
                    self.pages.insert(tab);
                    self.ensure_loaded();
                    self.render(tab);
                    self.update_status_item();
                }
            }
            "winc/pageClosed" => {
                if let Some(tab) = tab {
                    self.pages.remove(&tab);
                }
            }
            "winc/documentOpened" => {
                if self.workspace.is_some() {
                    self.ensure_loaded();
                    self.update_status_item();
                }
            }
            "winc/click" => {
                let Some(id) = params.get("id").and_then(Value::as_str) else {
                    return true;
                };
                match id {
                    "refresh" => {
                        self.refresh(true);
                        if let Some(tab) = tab {
                            self.render(tab);
                        } else {
                            self.render_all();
                        }
                        self.update_status_item();
                    }
                    "generate" => {
                        self.generate_and_present(tab);
                    }
                    _ => {}
                }
            }
            "winc/statusClicked"
                if params.get("id").and_then(Value::as_str) == Some("project-info") =>
            {
                self.refresh(true);
                self.update_status_item();
            }
            "winc/change" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                let value = params.get("value").unwrap_or(&Value::Null);
                match id {
                    "project" => {
                        if let Some(index) = value.as_u64() {
                            self.change_project(index as usize);
                            if self.persistent.auto_generate {
                                self.generate_and_present(tab);
                            } else {
                                self.set_status(
                                    StatusKind::Info,
                                    self.i18n.t("status.selection_changed"),
                                );
                                if let Some(tab) = tab {
                                    self.render(tab);
                                } else {
                                    self.render_all();
                                }
                                self.update_status_item();
                            }
                        }
                    }
                    "target" => {
                        if let Some(index) = value.as_u64() {
                            self.change_target(index as usize);
                            if self.persistent.auto_generate {
                                self.generate_and_present(tab);
                            } else {
                                self.set_status(
                                    StatusKind::Info,
                                    self.i18n.t("status.selection_changed"),
                                );
                                if let Some(tab) = tab {
                                    self.render(tab);
                                } else {
                                    self.render_all();
                                }
                                self.update_status_item();
                            }
                        }
                    }
                    "auto_generate" => {
                        if let Some(value) = value.as_bool() {
                            self.persistent.auto_generate = value;
                            self.persist_selection();
                            if let Some(tab) = tab {
                                self.render(tab);
                            } else {
                                self.render_all();
                            }
                            self.update_status_item();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        true
    }

    fn handle(&mut self, message: &Value) -> bool {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return true;
        };
        let params = message.get("params").unwrap_or(&Value::Null);
        if message.get("id").is_some() {
            send(json!({
                "id": message.get("id"),
                "error": { "code": -32601, "message": "Method not found" }
            }));
            return true;
        }
        self.handle_notification(method, params)
    }
}

fn run_protocol() {
    let mut input = io::stdin().lock();
    let mut app = App::default();
    while let Some(message) = read_message(&mut input) {
        if !app.handle(&message) {
            break;
        }
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    if let Some(exit_code) = run_cli(&args) {
        std::process::exit(exit_code);
    }
    run_protocol();
}

fn run_cli(args: &[String]) -> Option<i32> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "{PROGRAM_NAME} {}\n\nUSAGE:\n  {PROGRAM_NAME}                         Run as a Winc code plugin\n  {PROGRAM_NAME} --generate <workspace> [--project <file>] [--config <name>]\n  {PROGRAM_NAME} --selftest",
            env!("CARGO_PKG_VERSION")
        );
        return Some(0);
    }
    if args.iter().any(|arg| arg == "--selftest") {
        println!("{PROGRAM_NAME} {}", env!("CARGO_PKG_VERSION"));
        return Some(0);
    }
    let generate_index = args.iter().position(|arg| arg == "--generate")?;
    let Some(workspace_arg) = args.get(generate_index + 1) else {
        eprintln!("--generate requires a workspace folder");
        return Some(2);
    };
    let workspace = normalize_lexical(Path::new(workspace_arg));
    let project_arg = option_value(args, "--project");
    let config_arg = option_value(args, "--config");

    let (projects, warnings) = match project_arg {
        Some(raw_project) => {
            let path = if Path::new(raw_project).is_absolute() {
                normalize_lexical(Path::new(raw_project))
            } else {
                normalize_lexical(&workspace.join(raw_project))
            };
            let extension = path
                .extension()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let result = match extension.as_str() {
                "uvprojx" | "uvproj" => parse_keil_project(&path)
                    .map(|configs| Project {
                        ide: Ide::Keil,
                        path: path.clone(),
                        configs,
                        error: None,
                    })
                    .map_err(|error| error.to_string()),
                "ewp" => parse_iar_project(&path, None)
                    .map(|configs| Project {
                        ide: Ide::Iar,
                        path: path.clone(),
                        configs,
                        error: None,
                    })
                    .map_err(|error| error.to_string()),
                _ => Err("--project must point to .uvprojx, .uvproj or .ewp".to_string()),
            };
            match result {
                Ok(project) => (vec![project], Vec::new()),
                Err(error) => {
                    eprintln!("{error}");
                    return Some(1);
                }
            }
        }
        None => discover_projects(&workspace),
    };
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    let Some(project) = projects.first() else {
        eprintln!(
            "No Keil or IAR project was found in {}",
            workspace.display()
        );
        return Some(1);
    };
    let Some(config) = config_arg
        .and_then(|name| project.configs.iter().find(|config| config.name == name))
        .or_else(|| project.configs.first())
    else {
        eprintln!("The selected project has no usable target.");
        return Some(1);
    };
    let mut state = generator::load_state(&workspace);
    match generator::generate(&workspace, project, config, &mut state) {
        Ok(summary) => {
            println!(
                "Generated {} entries for {} / {}",
                summary.entries,
                summary.project.display(),
                summary.config
            );
            println!(
                "Includes: {}  Defines: {}",
                summary.includes, summary.defines
            );
            println!("Database: {}", summary.database_path.display());
            println!("clangd: {}", summary.clangd_path.display());
            Some(0)
        }
        Err(error) => {
            eprintln!("{error}");
            Some(1)
        }
    }
}

fn option_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let index = args.iter().position(|arg| arg == name)?;
    args.get(index + 1)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
}
