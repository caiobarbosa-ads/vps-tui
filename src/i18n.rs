//! Interface language: English, Portuguese or Spanish.
//!
//! Precedence: `--lang` flag, then `language` in hosts.toml, then the system
//! language, then English. Each text lives next to the code that shows it,
//! in the three languages, through the `t!` macro.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Pt,
    Es,
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Pt,
        2 => Lang::Es,
        _ => Lang::En,
    }
}

/// Language of the operating system, if it is one we support.
pub fn system() -> Option<Lang> {
    from_locale(&sys_locale::get_locale()?)
}

/// "pt-BR", "pt_PT.UTF-8", "es-AR"... -> language. Anything else -> `None`.
fn from_locale(locale: &str) -> Option<Lang> {
    match locale.get(..2)?.to_ascii_lowercase().as_str() {
        "en" => Some(Lang::En),
        "pt" => Some(Lang::Pt),
        "es" => Some(Lang::Es),
        _ => None,
    }
}

/// `t!(english, portuguese, spanish)`: only the current language's
/// expression is evaluated, so the arguments can be `format!(...)`.
#[macro_export]
macro_rules! t {
    ($en:expr, $pt:expr, $es:expr $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::En => $en,
            $crate::i18n::Lang::Pt => $pt,
            $crate::i18n::Lang::Es => $es,
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_parsing() {
        assert_eq!(from_locale("pt-BR"), Some(Lang::Pt));
        assert_eq!(from_locale("es_AR.UTF-8"), Some(Lang::Es));
        assert_eq!(from_locale("EN-us"), Some(Lang::En));
        assert_eq!(from_locale("fr-FR"), None);
        assert_eq!(from_locale("p"), None);
    }

    /// Every `t!(en, pt, es)` in the source: the English text has no accented
    /// letters, and Portuguese letters (ã, ç, õ...) never show up in the
    /// Spanish text, nor Spanish ones (ñ, ¿, ¡) in the Portuguese text.
    #[test]
    fn no_untranslated_text_leaks() {
        const PT_ONLY: &str = "ãõçâêôà";
        const ES_ONLY: &str = "ñ¿¡";
        let mut checked = 0;
        for (file, code) in sources(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
            // Tests never reach the screen.
            let mut rest = code.split("#[cfg(test)]").next().unwrap_or_default();
            while let Some(i) = rest.find("t!(") {
                let starts_word = !rest[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                if !starts_word {
                    rest = &rest[i + 3..]; // format!( and friends
                    continue;
                }
                let (texts, after) = string_literals_until_close(&rest[i + 3..]);
                rest = after;
                if texts.is_empty() {
                    continue; // `t!(...)` mentioned in a comment
                }
                let [en, pt, es] = texts.as_slice() else {
                    panic!("{file}: t! should hold exactly 3 texts: {texts:?}");
                };
                let has =
                    |text: &str, set: &str| text.to_lowercase().chars().any(|c| set.contains(c));
                assert!(
                    !en.chars().any(|c| c.is_alphabetic() && !c.is_ascii()),
                    "{file}: not English: {en:?}"
                );
                assert!(
                    !has(es, PT_ONLY),
                    "{file}: Portuguese in the Spanish text: {es:?}"
                );
                assert!(
                    !has(pt, ES_ONLY),
                    "{file}: Spanish in the Portuguese text: {pt:?}"
                );
                checked += 1;
            }
        }
        assert!(checked > 50, "only {checked} t! found: the parser broke");
    }

    fn sources(dir: std::path::PathBuf) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.extend(sources(path));
            } else if path.extension().is_some_and(|e| e == "rs") {
                let code = std::fs::read_to_string(&path).unwrap();
                out.push((path.display().to_string(), code));
            }
        }
        out
    }

    /// The string literals up to the `)` that closes the macro, and the code after it.
    fn string_literals_until_close(code: &str) -> (Vec<String>, &str) {
        let (mut texts, mut depth, mut chars) = (Vec::new(), 1, code.char_indices());
        while let Some((i, c)) = chars.next() {
            match c {
                '(' => depth += 1,
                ')' if depth == 1 => return (texts, &code[i + 1..]),
                ')' => depth -= 1,
                '"' => {
                    let mut text = String::new();
                    while let Some((_, c)) = chars.next() {
                        match c {
                            '"' => break,
                            '\\' => text.extend(chars.next().map(|(_, c)| c)),
                            c => text.push(c),
                        }
                    }
                    texts.push(text);
                }
                _ => {}
            }
        }
        (texts, "")
    }
}
