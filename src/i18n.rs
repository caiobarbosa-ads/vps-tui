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
}
