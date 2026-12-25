//! Interface languages, on the suite's `craft-i18n`. The English text is the key; the catalogs in
//! `i18n/` are compiled in. A text without a translation is shown in English.
//!
//! Only what people read in the window is translated. Results, errors from services, logs and
//! operation names stay as they are.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::LazyLock;

/// Languages the picker offers: code and the language's own name. A test keeps every catalog whole.
pub const OFFERED: [(&str, &str); 7] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh", "简体中文"),
];

static EMBEDDED: &craft_i18n::Embedded = &[
    ("de", "", include_str!("../i18n/de.tsv")),
    ("fr", "", include_str!("../i18n/fr.tsv")),
    ("es", "", include_str!("../i18n/es.tsv")),
    ("ja", "", include_str!("../i18n/ja.tsv")),
    ("ko", "", include_str!("../i18n/ko.tsv")),
    ("zh", "", include_str!("../i18n/zh.tsv")),
    // Made-up languages: accented and longer, and right to left. They show texts that are not
    // translated and layouts that do not stretch.
    #[cfg(test)]
    ("en-xa", "", include_str!("../i18n/en-XA.tsv")),
    #[cfg(test)]
    ("ar-xb", "", include_str!("../i18n/ar-XB.tsv")),
];

static ENGINE: LazyLock<craft_i18n::I18n> = LazyLock::new(|| {
    let mut offered = OFFERED.map(|(code, _)| code).to_vec();
    if cfg!(test) {
        offered.push(PSEUDO);
    }
    let (engine, problems) = craft_i18n::I18n::new(EMBEDDED, &offered);
    for problem in problems {
        eprintln!("translation catalog: {problem}");
    }
    engine
});

/// Position in `OFFERED` of the language in use.
#[cfg(not(test))]
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
// Tests run side by side, so each has its own.
#[cfg(test)]
thread_local!(static ACTIVE: AtomicUsize = const { AtomicUsize::new(0) });

#[cfg(not(test))]
fn active() -> usize {
    ACTIVE.load(Ordering::Relaxed)
}
#[cfg(test)]
fn active() -> usize {
    ACTIVE.with(|a| a.load(Ordering::Relaxed))
}
#[cfg(not(test))]
fn activate(at: usize) {
    ACTIVE.store(at, Ordering::Relaxed);
}
#[cfg(test)]
fn activate(at: usize) {
    ACTIVE.with(|a| a.store(at, Ordering::Relaxed));
}

/// The accented language tests use to find texts that are not translated.
pub const PSEUDO: &str = "en-xa";

fn lang() -> craft_i18n::Lang {
    let missing = if cfg!(test) { PSEUDO } else { "en" };
    let code = OFFERED.get(active()).map_or(missing, |(code, _)| code);
    ENGINE.from_code(code).unwrap_or(craft_i18n::Lang::EN)
}

/// Use the language with this code. An empty code means the language of the system.
pub fn set(code: &str) {
    let code = if code.is_empty() {
        ENGINE.code(ENGINE.system_lang())
    } else {
        code
    };
    let missing = if cfg!(test) && code == PSEUDO {
        usize::MAX
    } else {
        0
    };
    let at = OFFERED
        .iter()
        .position(|(c, _)| *c == code)
        .unwrap_or(missing);
    activate(at);
}

pub fn text(key: &str) -> String {
    ENGINE.t(lang(), key).to_string()
}

/// `one` and `other` are the English forms; both say `{n}`.
pub fn plural(one: &str, other: &str, n: i64) -> String {
    ENGINE.trn(lang(), u64::try_from(n).unwrap_or(0), one, other)
}

pub fn filled(key: &str, values: &[(&str, &str)]) -> String {
    craft_i18n::fmt(ENGINE.t(lang(), key), values)
}

/// `tla!("Text")`: the text in the language in use.
macro_rules! tla {
    ($key:literal) => {
        $crate::i18n::text($key)
    };
}

/// `tlf!("Hello {name}", "name" => name)`: the same, with values put in.
macro_rules! tlf {
    ($key:literal, $($name:literal => $value:expr),+ $(,)?) => {
        $crate::i18n::filled($key, &[$(($name, &$value.to_string())),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(tsv: &str) -> Vec<Vec<&str>> {
        tsv.lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.split('\t').collect())
            .collect()
    }

    #[test]
    fn catalogs_are_sound() {
        assert_eq!(ENGINE.check_all(), Vec::<String>::new());
    }

    #[test]
    fn every_text_has_a_row_in_every_language() {
        assert_eq!(EMBEDDED.len(), OFFERED.len() - 1 + 2, "English is built in");
        let english = rows(include_str!("../i18n/en.tsv"));
        for (code, _, tsv) in EMBEDDED {
            let have = rows(tsv);
            let missing: Vec<_> = english
                .iter()
                .filter(|e| !have.iter().any(|h| h[..2] == e[..2] && !h[2].is_empty()))
                .collect();
            assert!(missing.is_empty(), "{code} lacks: {missing:#?}");
        }
    }

    #[test]
    fn an_unknown_text_stays_as_it_is() {
        assert_eq!(text("No such text anywhere"), "No such text anywhere");
    }

    /// Texts used in the source that the English catalog does not list.
    #[test]
    fn every_text_in_the_source_is_in_the_catalog() -> std::io::Result<()> {
        let listed: Vec<String> = rows(include_str!("../i18n/en.tsv"))
            .iter()
            .map(|r| r[1].to_string())
            .collect();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        let mut seen = 0;
        for dir in [src.clone(), src.join("pages")] {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("i18n.rs") {
                    continue;
                }
                let code = std::fs::read_to_string(&path)?;
                for part in code.split("tla!(").chain(code.split("tlf!(")).skip(1) {
                    let Some(rest) = part.trim_start().strip_prefix('"') else {
                        continue;
                    };
                    let Some(end) = rest.find('"') else { continue };
                    let key = &rest[..end];
                    // Texts with escapes are left to the reader.
                    if key.contains('\\') {
                        continue;
                    }
                    seen += 1;
                    if !listed.iter().any(|l| l == key) {
                        missing.push(format!("{}: {key}", path.display()));
                    }
                }
            }
        }
        assert!(seen > 100, "only {seen} texts were found in the source");
        assert!(missing.is_empty(), "{missing:#?}");
        Ok(())
    }
}
