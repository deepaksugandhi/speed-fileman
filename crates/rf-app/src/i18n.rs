//! UI language. The app is English-only: the Turkish source string is the key, and the English text comes from
//! `i18n_en::EN`.
//!
//! `t!("Yeni klasör")` returns the English text. A missing text falls back to the Turkish source.
//! Strings produced on worker threads (e.g. date-group labels in a finished listing) are translated again where they are
//! drawn, via [`td`].
//!
//! The language setting is kept so that an old settings file (`language = "tr"`, `"de-DE"`, `"system"`) still loads;
//! every stored value reads as English.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The interface language. There is only English; any stored value loads as it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    En,
}

impl Lang {
    /// The code written to the settings file.
    pub fn code(self) -> &'static str {
        "en"
    }

    /// Every code reads as English ("tr", "de-DE", "system", ... from older settings files).
    pub fn from_code(_code: &str) -> Lang {
        Lang::En
    }
}

impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Lang::from_code(&String::deserialize(d)?))
    }
}

/// Sets the UI language. Only English exists, so this sets the number-format words of `rf-core` to English.
pub fn set(_lang: Lang) {
    rf_core::format::set_english(true);
    rf_core::format::set_relative_words(relative_words);
    rf_core::format::set_units(None);
}

/// The words of the relative times ("5 minutes ago") for `rf-core` (which has no table of its own).
fn relative_words(kind: rf_core::format::Relative) -> &'static str {
    use rf_core::format::Relative;
    match kind {
        Relative::Now => t("Az önce"),
        Relative::Minute => "{n} min ago",
        Relative::Hour => "{n} h ago",
        Relative::Day => "{n} d ago",
    }
}

/// Always false: the interface is English. Kept so the callers' number formats (decimal and thousands
/// separators, the % sign) stay where they are; their Turkish branches are never taken.
pub fn is_tr() -> bool {
    false
}

static EN: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| crate::i18n_en::EN.iter().copied().collect());

fn lookup(key: &str) -> Option<&'static str> {
    EN.get(key).copied()
}

/// Translates a Turkish literal. A missing entry falls back to the Turkish text.
pub fn t(tr: &'static str) -> &'static str {
    match lookup(tr) {
        Some(s) => s,
        None => {
            log::debug!("i18n: missing text for {tr:?}");
            tr
        }
    }
}

/// [`t`] for a tooltip with its key at the end ("Geri al  (Ctrl+Z)"): a text with no entry of its own gets the
/// words translated on their own and the key as it is.
pub fn t_tip(tr: &'static str) -> String {
    if let Some(s) = lookup(tr) {
        return s.to_string();
    }
    match tr.split_once("  (") {
        Some((words, key)) => format!("{}  ({key}", t(words)),
        None => t(tr).to_string(),
    }
}

/// The English text of a Turkish word pair that needs two different translations ("Açık" = "Light" theme vs "On" toggle).
pub fn tx(_tr: &'static str, en: &'static str) -> &'static str {
    en
}

/// A text that ends with a code in brackets, "<text> (kod <number>)": the text and the number.
fn coded(s: &str) -> Option<(&str, &str)> {
    let (head, code) = s.strip_suffix(')')?.rsplit_once(" (kod ")?;
    (!head.is_empty() && !code.is_empty() && code.chars().all(|c| c.is_ascii_digit() || c == '-')).then_some((head, code))
}

/// Translates a dynamic string that may be a known Turkish text (error messages from the lower crates, group labels,
/// built-in tag names...). Unknown strings are returned unchanged.
pub fn td(s: &str) -> String {
    if let Some(t) = lookup(s) {
        return t.to_string();
    }
    // "<text> (kod 87)": a text with a system code after it. The number makes the whole text one nobody listed.
    if let Some((head, code)) = coded(s) {
        return format!("{} ({} {code})", lookup(head).unwrap_or(head), lookup("kod").unwrap_or("code"));
    }
    // "<what>: <why>", each part on its own: an FTP error is "InternetConnect: zaman aşımı".
    if s.contains(": ") {
        let parts: Vec<&str> = s.split(": ").collect();
        if parts.iter().any(|p| lookup(p).is_some()) {
            return parts.iter().map(|p| lookup(p).unwrap_or(p)).collect::<Vec<_>>().join(": ");
        }
    }
    s.to_string()
}

/// Percentage: "53%".
pub fn pct(v: f32) -> String {
    format!("{v:.0}%")
}

fn counted(n: usize, one: &str, other: &str) -> String {
    (if n == 1 { one } else { other }).replace("{n}", &n.to_string())
}

/// "1 item" / "5 items".
pub fn items(n: usize) -> String {
    counted(n, "{n} item", "{n} items")
}

/// "3 items selected".
pub fn items_selected(n: usize) -> String {
    counted(n, "{n} item selected", "{n} items selected")
}

#[macro_export]
macro_rules! t {
    ($s:literal) => {
        $crate::i18n::t($s)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_keys_unique_and_nonempty() {
        let mut seen = std::collections::HashSet::new();
        for (tr, en) in crate::i18n_en::EN {
            assert!(seen.insert(*tr), "duplicate key {tr:?}");
            assert!(!en.is_empty(), "empty English for {tr:?}");
        }
        assert_eq!(EN.len(), crate::i18n_en::EN.len());
    }

    #[test]
    fn every_code_is_english() {
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(Lang::En.code(), "en");
        for code in ["en", "tr", "system", "de-DE", "xx-YY", ""] {
            assert_eq!(Lang::from_code(code), Lang::En, "{code:?}");
        }
    }

    #[test]
    fn old_settings_with_other_languages_still_load_as_english() {
        #[derive(Deserialize)]
        struct Settings {
            language: Lang,
        }
        for (text, want) in [("language = \"tr\"", "en"), ("language = \"other\"", "en"), ("language = \"de-DE\"", "en")] {
            let s: Settings = toml::from_str(text).expect("an old settings file must still parse");
            assert_eq!(s.language.code(), want, "{text}");
        }
    }

    #[test]
    fn english_is_the_only_language() {
        set(Lang::from_code("tr"));
        assert_eq!(t("Yeni klasör"), "New folder");
        assert_eq!(items(1), "1 item");
        assert_eq!(items(3), "3 items");
        assert_eq!(items_selected(2), "2 items selected");
        assert_eq!(pct(53.), "53%");
        assert_eq!(td("Klasör bulunamadı: C:/x"), "Folder not found: C:/x");
        // a text with a system code after it is translated around its number
        assert_eq!(td("Listeleme hatası (kod 87)"), "Listing error (code 87)");
        // FTP's "<step>: <reason>" errors: every part that is listed is translated, a name that is not kept as it is
        assert_eq!(td("FTP bağlantısı: zaman aşımı"), "FTP connection: timed out");
        assert_eq!(td("InternetConnect: zaman aşımı"), "InternetConnect: timed out");
        assert_eq!(td("FTP listeleme: bağlantı kesildi"), "FTP listing: the connection was lost");
        assert_eq!(td("Listeleme hatası (kod -5)"), "Listing error (code -5)");
        assert_eq!(td("bilinmeyen bir metin (kod 3)"), "bilinmeyen bir metin (code 3)", "a text nobody listed keeps its words");
        assert_eq!(td("rapor (kod yok).txt"), "rapor (kod yok).txt", "a file's name that only looks like it is left alone");
        assert_eq!(coded("Listeleme hatası (kod 87)"), Some(("Listeleme hatası", "87")));
        assert_eq!(coded("(kod 87)"), None);
        assert_eq!(coded("Listeleme hatası (kod )"), None);
        assert_eq!(td("kullanıcı dosyası.txt"), "kullanıcı dosyası.txt");
        assert_eq!(rf_core::format::size(1536), "1.50 KB");
        assert_eq!(relative_words(rf_core::format::Relative::Now), "Just now");
        assert_eq!(relative_words(rf_core::format::Relative::Minute), "{n} min ago");
        assert_eq!(relative_words(rf_core::format::Relative::Day), "{n} d ago");
        assert!(!is_tr());
    }
}
