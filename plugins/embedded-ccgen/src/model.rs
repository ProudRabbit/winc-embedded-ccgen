use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ide {
    Keil,
    Iar,
}

impl Ide {
    pub fn label(self) -> &'static str {
        match self {
            Ide::Keil => "Keil MDK",
            Ide::Iar => "IAR EWARM",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub ide: Ide,
    pub path: PathBuf,
    pub configs: Vec<Config>,
    pub error: Option<String>,
}

impl Project {
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub name: String,
    pub toolchain: String,
    pub device: String,
    pub include_count: usize,
    pub define_count: usize,
    pub source_count: usize,
    pub details: ConfigDetails,
}

#[derive(Debug, Clone, Default)]
pub struct ConfigDetails {
    pub includes: Vec<PathBuf>,
    pub system_includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub undefines: Vec<String>,
    pub preincludes: Vec<PathBuf>,
    pub misc_flags: Vec<String>,
    pub cpu: Option<String>,
    pub std_c: Option<String>,
    pub std_cpp: Option<String>,
    pub extra_macros: Vec<String>,
    pub sources: Vec<SourceUnit>,
}

#[derive(Debug, Clone)]
pub struct SourceUnit {
    pub file: PathBuf,
    pub includes: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub undefines: Vec<String>,
    pub preincludes: Vec<PathBuf>,
    pub misc_flags: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PluginState {
    #[serde(default)]
    pub selected_project: Option<String>,
    #[serde(default)]
    pub selected_targets: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub auto_generate: bool,
    #[serde(default)]
    pub last_database_hash: Option<String>,
    #[serde(default)]
    pub last_clangd_hash: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            selected_project: None,
            selected_targets: std::collections::BTreeMap::new(),
            auto_generate: true,
            last_database_hash: None,
            last_clangd_hash: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GenerationSummary {
    pub project: PathBuf,
    pub config: String,
    pub entries: usize,
    pub includes: usize,
    pub defines: usize,
    pub database_path: PathBuf,
    pub clangd_path: PathBuf,
    pub cache_path: PathBuf,
    pub backups: Vec<PathBuf>,
}
