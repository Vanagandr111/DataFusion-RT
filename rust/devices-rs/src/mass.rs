//! Разбор строк весов — точный перенос `app/utils/parsers.py`.

use regex::Regex;
use std::sync::OnceLock;

/// Заменяет неразрывные/типографские дефисы и схлопывает пробелы.
/// Аналог `sanitize_ascii_line`.
pub fn sanitize_ascii_line(raw: &str) -> String {
    let cleaned = raw.replace('\u{0}', " ").trim().to_string();
    let cleaned = cleaned
        .replace('\u{2212}', "-")
        .replace('\u{2013}', "-")
        .replace('\u{2014}', "-");
    collapse_spaces(&cleaned)
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

struct Patterns {
    mass: Regex,
    gross: Regex,
    bare: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        mass: Regex::new(
            r"(?i)(?P<sign>[+-])?\s*(?P<value>\d+(?:[.,]\d+)?)\s*(?P<suffix>[+-])?\s*(?P<unit>g|kg|mg|lb|lbs|oz)\b",
        )
        .expect("mass pattern"),
        gross: Regex::new(
            r"(?i)(?:gross|nett?|net)\s*[:=]?\s*(?P<sign>[+-])?\s*(?P<value>\d+(?:[.,]\d+)?)\s*(?P<suffix>[+-])?",
        )
        .expect("gross pattern"),
        bare: Regex::new(r"(?P<sign>[+-])?\s*(?P<value>\d+(?:[.,]\d+)?)\s*(?P<suffix>[+-])?")
            .expect("bare pattern"),
    })
}

fn value_and_sign(caps: &regex::Captures<'_>) -> Option<f64> {
    let value = caps.name("value")?.as_str().replace(',', ".");
    let sign = caps
        .name("sign")
        .map(|m| m.as_str())
        .or_else(|| caps.name("suffix").map(|m| m.as_str()))
        .unwrap_or("");
    format!("{sign}{value}").parse::<f64>().ok()
}

/// Разбирает строку весов в массу. Аналог `parse_mass_line` без логирования.
pub fn parse_mass_line(raw: &str) -> Option<f64> {
    let cleaned = sanitize_ascii_line(raw);
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_lowercase();
    if lower.contains("err") || lower.contains("error") {
        return None;
    }
    let p = patterns();
    for re in [&p.mass, &p.gross, &p.bare] {
        if let Some(caps) = re.captures(&cleaned) {
            if let Some(v) = value_and_sign(&caps) {
                return Some(v);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_grams() {
        assert_eq!(parse_mass_line("  41.28 g"), Some(41.28));
        assert_eq!(parse_mass_line("+41.280 kg"), Some(41.28));
        assert_eq!(parse_mass_line("-0.72 g"), Some(-0.72));
    }

    #[test]
    fn comma_decimal() {
        assert_eq!(parse_mass_line("41,28 g"), Some(41.28));
    }

    #[test]
    fn trailing_sign() {
        assert_eq!(parse_mass_line("41.28- g"), Some(-41.28));
        assert_eq!(parse_mass_line("41.28+ g"), Some(41.28));
    }

    #[test]
    fn gross_nett_forms() {
        assert_eq!(parse_mass_line("Gross: 1205.4"), Some(1205.4));
        assert_eq!(parse_mass_line("net=37.1"), Some(37.1));
    }

    #[test]
    fn error_markers_rejected() {
        assert_eq!(parse_mass_line("Error"), None);
        assert_eq!(parse_mass_line("ERR 00"), None);
        assert_eq!(parse_mass_line("  "), None);
        assert_eq!(parse_mass_line("LLLLLL G"), None);
    }

    #[test]
    fn unicode_minus() {
        assert_eq!(parse_mass_line("\u{2212}12.5 g"), Some(-12.5));
    }

    #[test]
    fn sanitize_collapses_spaces() {
        assert_eq!(sanitize_ascii_line("  a   b  "), "a b");
        assert_eq!(sanitize_ascii_line("a\u{0}b"), "a b");
    }

    #[test]
    fn status_only_sign_rejected() {
        assert_eq!(parse_mass_line("+"), None);
        assert_eq!(parse_mass_line("ST,GS"), None);
    }
}
