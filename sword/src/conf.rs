//! A module's `.conf`.
//!
//! ```text
//! [LXX]                                    name: "LXX"
//! DataPath=./modules/texts/ztext/lxx/      get("DataPath") -> Some("./modules/texts/ztext/lxx/")
//! About=One line \                         a trailing backslash joins the next line
//! and the next.
//! ```

use std::path::{Component, PathBuf};

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conf {
    pub name: String,
    /// In file order; a key may repeat (`GlobalOptionFilter`).
    pub entries: Vec<(String, String)>,
}

impl Conf {
    pub fn parse(text: &str) -> Conf {
        let mut conf = Conf {
            name: String::new(),
            entries: Vec::new(),
        };
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        while let Some(line) = lines.next() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                conf.name = name.to_owned();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let mut value = value.trim().to_owned();
            while let Some(head) = value.strip_suffix('\\') {
                value = format!("{head}{}", lines.next().unwrap_or("").trim_end());
            }
            conf.entries.push((key.trim().to_owned(), value));
        }
        conf
    }

    /// The first value of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        let (_, value) = self.entries.iter().find(|(k, _)| k == key)?;
        Some(value)
    }

    /// `DataPath`, relative to the module root and never outside it.
    pub(crate) fn data_path(&self) -> Result<PathBuf, Error> {
        let path = PathBuf::from(self.get("DataPath").unwrap_or(""));
        let inside = path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if inside {
            Ok(path)
        } else {
            Err(Error::Unsupported("DataPath", path.display().to_string()))
        }
    }

    /// Refuses what [`crate::ztext`] and [`crate::osis`] can't read. SWORD's defaults: an
    /// unstated `Encoding` is Latin-1, an unstated `CompressType` LZSS.
    pub(crate) fn check(&self) -> Result<(), Error> {
        for (key, want, default) in [
            ("ModDrv", "zText", ""),
            ("SourceType", "OSIS", "Plaintext"),
            ("Encoding", "UTF-8", "Latin-1"),
            ("CompressType", "ZIP", "LZSS"),
        ] {
            let have = self.get(key).unwrap_or(default);
            if !have.eq_ignore_ascii_case(want) {
                return Err(Error::Unsupported(key, have.to_owned()));
            }
        }
        match self.get("CipherKey") {
            Some(_) => Err(Error::Unsupported("CipherKey", "(locked)".to_owned())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_repeats_and_continued_lines() {
        let conf = Conf::parse("# c\n[KJV]\nAbout=One \\\ntwo\\\n three\nFilter=a\nFilter = b\n");
        assert_eq!(conf.name, "KJV");
        assert_eq!(conf.get("About"), Some("One two three"));
        assert_eq!(conf.entries.len(), 3);
        assert_eq!(conf.get("Filter"), Some("a"));
        assert_eq!(conf.get("filter"), None);
    }
}
