//! ```text
//! x-apparatus="Jhn.1.18#07=N(K)O;base:NA28+NA27+SBL+WH+Treg:θεὸς;variant:Tyn+TR+Byz:υἱός"
//! → the readings and their witnesses at word 7
//! ```

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Apparatus {
    /// STEP's full address and type, including alternate numbering.
    pub source: String,
    pub readings: Vec<Reading>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reading {
    pub kind: ReadingKind,
    /// Empty for an omission.
    pub text: String,
    /// STEP edition or witness sigla, including any word displacement suffix.
    pub editions: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadingKind {
    Base,
    Variant,
    Spelling,
}

impl ReadingKind {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Variant => "variant",
            Self::Spelling => "spelling",
        }
    }
}

impl Apparatus {
    /// Attribute value for a USFM word. Separators in readings are escaped.
    pub fn attribute(&self) -> String {
        let mut out = escape(&self.source);
        for r in &self.readings {
            let kind = r.kind.name();
            let editions = r
                .editions
                .iter()
                .map(|s| escape(s))
                .collect::<Vec<_>>()
                .join("+");
            out.push_str(&format!(";{kind}:{editions}:{}", escape(&r.text)));
        }
        out
    }

    pub(super) fn parse(value: &str) -> Option<Self> {
        let mut fields = value.split(';');
        let source = unescape(fields.next()?);
        let mut readings = Vec::new();
        for field in fields {
            let (kind, rest) = field.split_once(':')?;
            let (editions, text) = rest.split_once(':')?;
            let kind = match kind {
                "base" => ReadingKind::Base,
                "variant" => ReadingKind::Variant,
                "spelling" => ReadingKind::Spelling,
                _ => return None,
            };
            readings.push(Reading {
                kind,
                text: unescape(text),
                editions: editions
                    .split('+')
                    .filter(|s| !s.is_empty())
                    .map(unescape)
                    .collect(),
            });
        }
        (!readings.is_empty()).then_some(Self { source, readings })
    }
}

fn escape(s: &str) -> String {
    s.replace('%', "%25")
        .replace(';', "%3B")
        .replace(':', "%3A")
        .replace('+', "%2B")
        .replace('"', "%22")
        .replace('\\', "%5C")
        .replace('|', "%7C")
}

fn unescape(s: &str) -> String {
    s.replace("%3B", ";")
        .replace("%3A", ":")
        .replace("%2B", "+")
        .replace("%22", "\"")
        .replace("%5C", "\\")
        .replace("%7C", "|")
        .replace("%25", "%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_characters_round_trip_in_an_attribute() {
        let a = Apparatus {
            source: "Ref(1+2)".into(),
            readings: vec![Reading {
                kind: ReadingKind::Variant,
                text: r#"%3B;:+"\|"#.into(),
                editions: vec!["A+B".into(), "C".into()],
            }],
        };
        let value = a.attribute();
        assert!(!value.contains(['"', '\\', '|']));
        assert_eq!(Apparatus::parse(&value), Some(a));
    }
}

#[test]
fn empty_editions_are_an_empty_list() {
    let a = Apparatus::parse("id;base::a").unwrap();
    assert!(a.readings[0].editions.is_empty());
}
