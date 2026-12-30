use std::collections::HashMap;

pub struct I18n {
    values: HashMap<String, String>,
}

impl I18n {
    pub fn load(locale: &str) -> Self {
        let source = if locale == "zh-CN" {
            include_str!("../locales/zh-CN.json")
        } else {
            include_str!("../locales/en-US.json")
        };
        let values = serde_json::from_str(source).unwrap_or_default();
        Self { values }
    }

    pub fn t(&self, key: &str) -> String {
        self.values
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    pub fn format(&self, key: &str, replacements: &[(&str, String)]) -> String {
        let mut text = self.t(key);
        for (name, value) in replacements {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }
}
