//! ```text
//! [macula-greek]                      Source { key: "macula-greek",
//! commit = "8423afe…"           →              fields: {"commit": "8423afe…", …} }
//! ```

use std::collections::BTreeMap;

pub struct Source {
    pub key: String,
    pub fields: BTreeMap<String, String>,
}

impl Source {
    pub fn get(&self, field: &str) -> Result<&str, String> {
        self.fields
            .get(field)
            .map(String::as_str)
            .ok_or_else(|| format!("sources.toml [{}] has no {field}", self.key))
    }

    /// The line a pack carries: attribution, where it came from, and any change.
    pub fn licence(&self) -> Result<String, String> {
        let mut line = format!(
            "{} Source: {} @ {}, {}.",
            self.get("attribution")?,
            self.get("repo")?,
            self.get("commit")?,
            self.get("path")?
        );
        if let Ok(change) = self.get("change") {
            line.push_str(&format!(" Changes: {change}."));
        }
        Ok(line)
    }
}

pub fn read(text: &str) -> Result<Vec<Source>, String> {
    let mut out: Vec<Source> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push(Source {
                key: key.to_owned(),
                fields: BTreeMap::new(),
            });
            continue;
        }
        let (field, value) = line
            .split_once('=')
            .map(|(f, v)| (f.trim(), v.trim()))
            .filter(|(_, v)| v.len() >= 2 && v.starts_with('"') && v.ends_with('"'))
            .ok_or_else(|| format!("sources.toml line {}: not key = \"value\"", at + 1))?;
        out.last_mut()
            .ok_or_else(|| format!("sources.toml line {}: before any [section]", at + 1))?
            .fields
            .insert(field.to_owned(), value[1..value.len() - 1].to_owned());
    }
    Ok(out)
}

pub fn find<'a>(sources: &'a [Source], key: &str) -> Result<&'a Source, String> {
    sources
        .iter()
        .find(|s| s.key == key)
        .ok_or_else(|| format!("sources.toml has no [{key}]"))
}
