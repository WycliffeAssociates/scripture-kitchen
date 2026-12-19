//! A tap's menu/v1.json and its entries in publication order.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Menu {
    pub schema: u32,
    pub resources: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub language: Option<String>,
    pub language_name: Option<String>,
    pub language_autonym: Option<String>,
    pub versification: Option<String>,
    pub direction: Option<String>,
    pub licence: String,
    pub version: Option<String>,
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    New,
    Update,
    Current,
}

impl Menu {
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        let menu: Self = serde_json::from_slice(json).map_err(|e| format!("menu: {e}"))?;
        if menu.schema != 1 {
            return Err(format!(
                "menu: schema {} (this tiffin reads 1)",
                menu.schema
            ));
        }
        Ok(menu)
    }
}

#[cfg(feature = "sqlite")]
impl crate::Library {
    /// Match exact resource ids and compare SHA-256 as hexadecimal.
    pub fn status<'m>(&self, menu: &'m Menu) -> Result<Vec<(&'m Entry, State)>, crate::Error> {
        let installed = self.resources()?;
        Ok(menu
            .resources
            .iter()
            .map(|entry| {
                let state = match installed.iter().find(|have| have.id == entry.id) {
                    None => State::New,
                    Some(have) => {
                        let digest = match entry.kind.as_str() {
                            "notes" | "articles" | "links" => have.notes_sha256.as_deref(),
                            _ => Some(have.sha256.as_str()),
                        };
                        if digest.is_some_and(|sha| sha.eq_ignore_ascii_case(&entry.sha256)) {
                            State::Current
                        } else {
                            State::Update
                        }
                    }
                };
                (entry, state)
            })
            .collect())
    }
}
