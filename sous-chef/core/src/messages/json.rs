//! `JSON.stringify`'s spelling of a message.
//!
//! ```text
//! string("a\"b\u{1}")  → "a\"b\u0001"
//! number(0.0123)       → 0.0123        number(1e21) → 1e+21
//! number(-0.0)         → 0             number(5e-7) → 5e-7
//! ```

use super::{Message, Query, QueryPart, Value};

pub fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `Number.prototype.toString`: the shortest digits that round-trip, in
/// positional notation from 1e-6 up to 1e21 and exponential outside.
pub fn number(out: &mut String, value: f64) {
    if !value.is_finite() {
        out.push_str("null");
        return;
    }
    if value == 0.0 {
        out.push('0');
        return;
    }
    if value < 0.0 {
        out.push('-');
    }
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exponent.parse::<i32>().expect("an integer exponent") + 1;
    if k <= n && n <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-n) as usize));
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if n - 1 < 0 { '-' } else { '+' });
        out.push_str(&(n - 1).abs().to_string());
    }
}

fn value(out: &mut String, value: &Value) {
    match value {
        Value::Str(text) => string(out, text),
        Value::Num(n) => number(out, *n),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
    }
}

fn key(out: &mut String, name: &str) {
    string(out, name);
    out.push(':');
}

fn boolean(out: &mut String, flag: bool) {
    out.push_str(if flag { "true" } else { "false" });
}

fn query(out: &mut String, query: &Query) {
    match query {
        Query::Literal {
            purpose,
            needle,
            case_sensitive,
            whole_word,
        } => {
            out.push_str("{\"kind\":\"literal\",\"purpose\":");
            string(out, purpose.name());
            out.push(',');
            key(out, "needle");
            string(out, needle);
            out.push(',');
            key(out, "caseSensitive");
            boolean(out, *case_sensitive);
            out.push(',');
            key(out, "wholeWord");
            boolean(out, *whole_word);
            out.push('}');
        }
        Query::Regex {
            purpose,
            source,
            shape,
        } => {
            out.push_str("{\"kind\":\"regex\",\"purpose\":");
            string(out, purpose.name());
            out.push(',');
            key(out, "source");
            string(out, source);
            out.push_str(",\"flags\":\"u\",\"shape\":[");
            for (at, part) in shape.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                match part {
                    QueryPart::Text(text) => {
                        out.push('{');
                        key(out, "text");
                        string(out, text);
                    }
                    QueryPart::Class(class) => {
                        out.push('{');
                        key(out, "class");
                        string(out, class);
                    }
                }
                out.push('}');
            }
            out.push_str("]}");
        }
    }
}

pub fn message(out: &mut String, message: &Message) {
    out.push('{');
    key(out, "id");
    string(out, message.id);
    out.push_str(",\"params\":{");
    for (at, (name, held)) in message.params.iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        key(out, name);
        value(out, held);
    }
    out.push_str("},\"queries\":[");
    for (at, held) in message.queries.iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        query(out, held);
    }
    out.push_str("]}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(value: f64) -> String {
        let mut out = String::new();
        number(&mut out, value);
        out
    }

    #[test]
    fn numbers_spell_as_javascript_spells_them() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (3.0, "3"),
            (895.0, "895"),
            (0.0123, "0.0123"),
            (3.45703125, "3.45703125"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (5e-7, "5e-7"),
            (1.25e-7, "1.25e-7"),
            (-2.5, "-2.5"),
        ];
        for (value, want) in cases {
            assert_eq!(num(value), want, "{value:e}");
        }
    }

    #[test]
    fn strings_escape_as_javascript_escapes_them() {
        let mut out = String::new();
        string(&mut out, "a\"b\\c\u{1}\u{7f}\n\u{2028}’");
        assert_eq!(out, "\"a\\\"b\\\\c\\u0001\u{7f}\\n\u{2028}’\"");
    }
}
