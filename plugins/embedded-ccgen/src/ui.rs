use std::path::Path;

use serde_json::{Value, json};

use crate::i18n::I18n;
use crate::model::{Config, GenerationSummary, Project};

#[derive(Debug, Clone, Copy)]
pub enum StatusKind {
    Info,
    Success,
    Warning,
    Error,
}

impl StatusKind {
    fn tone(self) -> Option<&'static str> {
        match self {
            StatusKind::Info => Some("info"),
            StatusKind::Success => Some("success"),
            StatusKind::Warning => Some("warning"),
            StatusKind::Error => Some("error"),
        }
    }
}

pub struct UiSnapshot<'a> {
    pub i18n: &'a I18n,
    pub workspace: Option<&'a Path>,
    pub remote_workspace: bool,
    pub projects: &'a [Project],
    pub selected_project: Option<usize>,
    pub selected_config: Option<usize>,
    pub auto_generate: bool,
    pub status_kind: StatusKind,
    pub status_text: &'a str,
    pub last_result: Option<&'a GenerationSummary>,
}

pub fn build_nodes(snapshot: &UiSnapshot<'_>) -> Vec<Value> {
    let tr = snapshot.i18n;
    let mut nodes = vec![json!({ "type": "heading", "text": tr.t("page.heading") })];

    if snapshot.remote_workspace {
        nodes.push(json!({
            "type": "text",
            "tone": "warning",
            "text": tr.t("remote.unsupported")
        }));
        return nodes;
    }
    let Some(workspace) = snapshot.workspace else {
        nodes.push(json!({ "type": "text", "muted": true, "text": tr.t("no.workspace") }));
        return nodes;
    };

    nodes.push(toolbar(snapshot, !snapshot.projects.is_empty()));

    if snapshot.projects.is_empty() {
        nodes.push(json!({
            "type": "text",
            "id": "status",
            "tone": snapshot.status_kind.tone(),
            "text": if snapshot.status_text.is_empty() {
                tr.t("no.projects")
            } else {
                snapshot.status_text.to_string()
            }
        }));
        return nodes;
    }

    let project_options = snapshot
        .projects
        .iter()
        .map(|project| {
            let relative = project
                .path
                .strip_prefix(workspace)
                .unwrap_or(&project.path)
                .to_string_lossy();
            format!("{} · {}", project.ide.label(), relative)
        })
        .collect::<Vec<_>>();
    nodes.push(json!({
        "type": "select",
        "id": "project",
        "label": tr.t("project.label"),
        "options": project_options,
        "value": snapshot.selected_project
    }));

    let selected_project = snapshot
        .selected_project
        .and_then(|index| snapshot.projects.get(index));
    let selected_config = selected_project.and_then(|project| {
        snapshot
            .selected_config
            .and_then(|index| project.configs.get(index))
    });

    if let Some(project) = selected_project {
        if let Some(error) = &project.error {
            nodes.push(json!({
                "type": "text",
                "tone": "error",
                "text": tr.format("status.project_error", &[("error", error.clone())])
            }));
        } else if project.configs.is_empty() {
            nodes.push(json!({
                "type": "text",
                "tone": "warning",
                "text": tr.t("no.targets")
            }));
        } else {
            let target_options = project
                .configs
                .iter()
                .map(target_option)
                .collect::<Vec<_>>();
            nodes.push(json!({
                "type": "select",
                "id": "target",
                "label": tr.t("target.label"),
                "options": target_options,
                "value": snapshot.selected_config
            }));
        }
    }

    nodes.push(json!({
        "type": "checkbox",
        "id": "auto_generate",
        "label": tr.t("auto_generate"),
        "value": snapshot.auto_generate
    }));

    nodes.push(json!({
        "type": "text",
        "id": "status",
        "tone": snapshot.status_kind.tone(),
        "text": snapshot.status_text
    }));

    if let (Some(project), Some(config)) = (selected_project, selected_config)
        && project.error.is_none()
    {
        nodes.extend(detail_nodes(tr, workspace, project, config));
    }

    if let Some(summary) = snapshot.last_result {
        nodes.push(json!({
            "type": "heading",
            "id": "output-title",
            "text": tr.t("output.title")
        }));
        let mut items = vec![
            format!(
                "{}: {}",
                tr.t("output.database"),
                summary.database_path.display()
            ),
            format!(
                "{}: {}",
                tr.t("output.clangd"),
                summary.clangd_path.display()
            ),
            format!("{}: {}", tr.t("output.cache"), summary.cache_path.display()),
        ];
        for backup in &summary.backups {
            items.push(format!("{}: {}", tr.t("output.backup"), backup.display()));
        }
        nodes.push(json!({ "type": "list", "id": "generated-files", "items": items }));
    }

    nodes
}

fn toolbar(snapshot: &UiSnapshot<'_>, can_generate: bool) -> Value {
    let tr = snapshot.i18n;
    let generate_text = if snapshot.last_result.is_some() {
        tr.t("regenerate")
    } else {
        tr.t("generate")
    };
    json!({
        "type": "box",
        "id": "toolbar",
        "direction": "row",
        "gap": 6,
        "children": [
            {
                "type": "button",
                "id": "refresh",
                "text": tr.t("refresh"),
                "icon": "winc:refresh",
                "compact": true,
                "tooltip": tr.t("refresh.tooltip")
            },
            {
                "type": "button",
                "id": "generate",
                "text": generate_text,
                "icon": "winc:generate",
                "primary": true,
                "disabled": !can_generate,
                "tooltip": tr.t("generate.tooltip")
            }
        ]
    })
}

fn target_option(config: &Config) -> String {
    let mut text = format!("{} · {}", config.name, config.toolchain);
    if !config.device.is_empty() {
        text.push_str(" · ");
        text.push_str(&config.device);
    }
    text
}

fn detail_nodes(tr: &I18n, workspace: &Path, project: &Project, config: &Config) -> Vec<Value> {
    let relative_project = project
        .path
        .strip_prefix(workspace)
        .unwrap_or(&project.path)
        .to_string_lossy()
        .into_owned();
    let mut rows = vec![
        (tr.t("details.ide"), project.ide.label().to_string()),
        (tr.t("details.project"), relative_project),
        (tr.t("details.target"), config.name.clone()),
        (tr.t("details.toolchain"), config.toolchain.clone()),
    ];
    if !config.device.is_empty() {
        rows.push((tr.t("details.device"), config.device.clone()));
    }
    rows.push((tr.t("details.sources"), config.source_count.to_string()));
    rows.push((tr.t("details.includes"), config.include_count.to_string()));
    rows.push((tr.t("details.defines"), config.define_count.to_string()));

    let mut nodes = vec![json!({
        "type": "heading",
        "id": "details-title",
        "text": tr.t("details.title")
    })];
    for (index, (label, value)) in rows.into_iter().enumerate() {
        nodes.push(json!({
            "type": "text",
            "id": format!("detail-{index}"),
            "spans": [
                { "text": format!("{label}: "), "bold": true },
                { "text": value }
            ]
        }));
    }
    nodes
}
