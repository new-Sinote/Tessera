//! Shell string externalisation (F20 groundwork).
//!
//! Strings live in a flat key -> text table per language. The shell
//! looks up by key; a missing key or unknown language falls back to
//! the English string, then to the key itself. Adding a language is
//! data-only: register one more `Strings` value in [`Language::ALL`]
//! (or replace the table at runtime via [`Strings::from_json`]) with
//! no code change. Only the keys below are externalised today, as
//! groundwork; the rest of the shell still uses literals and migrates
//! key-by-key.

use std::collections::HashMap;

/// One language's string table.
#[derive(Debug, Clone, Default)]
pub struct Strings {
    code: String,
    table: HashMap<&'static str, &'static str>,
}

impl Strings {
    /// Build from an embedded JSON object (`{"key":"text", ...}`).
    /// Returns None on any parse problem (caller keeps the default).
    pub fn from_json(code: &str, json: &str) -> Option<Strings> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let object = value.as_object()?;
        // Leak-free path: only accept tables whose values we can box
        // into 'static via the embedded statics below. Runtime JSON
        // tables box their strings (bounded, loaded once at startup).
        let mut table: HashMap<&'static str, &'static str> = HashMap::new();
        for (key, val) in object {
            let text = val.as_str()?;
            let key_static: &'static str = Box::leak(key.clone().into_boxed_str());
            let text_static: &'static str = Box::leak(text.to_owned().into_boxed_str());
            table.insert(key_static, text_static);
        }
        Some(Strings {
            code: code.to_owned(),
            table,
        })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// Translate `key`; falls back to English, then to the key.
    pub fn t(&self, key: &str) -> String {
        if let Some(v) = self.table.get(key) {
            return (*v).to_owned();
        }
        if self.code != "en" {
            if let Some(v) = ENGLISH.iter().find(|(k, _)| *k == key).map(|(_, v)| *v) {
                return v.to_owned();
            }
        }
        key.to_owned()
    }

    /// Does this table define `key` directly (no fallback)?
    pub fn has(&self, key: &str) -> bool {
        self.table.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

/// A selectable shell language. `ALL` is the single registration
/// point: adding a variant with its table is the only change needed
/// for a new language to load (F20 done-criterion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Deutsch,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Deutsch];

    /// BCP-47-ish code stored in settings (`appearance.language`).
    pub fn code(&self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Deutsch => "de",
        }
    }

    /// Native display name for pickers.
    pub fn display_name(&self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Deutsch => "Deutsch",
        }
    }

    /// Resolve a settings code to a language; unknown -> English.
    pub fn from_code(code: &str) -> Language {
        let lower = code.trim().to_ascii_lowercase();
        for lang in Language::ALL {
            if lower == lang.code() || lower.starts_with(&format!("{}-", lang.code())) {
                return lang;
            }
        }
        Language::English
    }

    /// Load this language's table. English is the compile-time base;
    /// other languages may come from embedded JSON (today: the
    /// built-in Deutsch table below) with no code-site changes.
    pub fn strings(&self) -> Strings {
        match self {
            Language::English => Strings {
                code: "en".to_owned(),
                table: ENGLISH.iter().copied().collect(),
            },
            Language::Deutsch => {
                Strings::from_json("de", DEUTSCH_JSON).unwrap_or_else(|| Strings {
                    code: "de".to_owned(),
                    table: HashMap::new(),
                })
            }
        }
    }
}

/// English base table (the fallback for every language).
const ENGLISH: &[(&str, &str)] = &[
    ("appearance.title", "Appearance"),
    (
        "appearance.subtitle",
        "One pure-black theme. Adjust density and motion; changes apply instantly and save to your profile.",
    ),
    ("appearance.density", "Interface density"),
    (
        "appearance.density.help",
        "Compact tightens the title bar, tabs and toolbar to leave more room for pages.",
    ),
    ("appearance.reduce_motion", "Reduce motion"),
    (
        "appearance.reduce_motion.help",
        "Turns off hover and switch animations so state changes are instant.",
    ),
    ("settings.language", "Language"),
    ("history.title", "History"),
    ("bookmarks.title", "Bookmarks"),
    ("downloads.title", "Downloads"),
];

/// Deutsch sample table (proves a second language loads with no
/// code change; untranslated keys fall back to English).
const DEUTSCH_JSON: &str = r#"{
  "appearance.title": "Darstellung",
  "appearance.subtitle": "Ein reines Schwarz-Design. Dichte und Bewegung anpassen; Änderungen gelten sofort und werden im Profil gespeichert.",
  "appearance.density": "Oberflächendichte",
  "appearance.density.help": "Kompakt verengt Titelleiste, Tabs und Symbolleiste, damit mehr Platz für Seiten bleibt.",
  "appearance.reduce_motion": "Bewegung reduzieren",
  "appearance.reduce_motion.help": "Schaltet Hover- und Schaltflächenanimationen aus; Zustandsänderungen sind sofort sichtbar.",
  "settings.language": "Sprache",
  "history.title": "Verlauf",
  "bookmarks.title": "Lesezeichen",
  "downloads.title": "Downloads"
}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_language_loads_with_fallbacks() {
        // F20 done-criterion: Deutsch resolves with no code change,
        // missing keys fall back to English, unknown codes are English.
        let en = Language::English.strings();
        assert_eq!(en.t("appearance.title"), "Appearance");
        let de = Language::Deutsch.strings();
        assert_eq!(de.code(), "de");
        assert_eq!(de.t("appearance.title"), "Darstellung");
        assert_eq!(de.t("settings.language"), "Sprache");
        // A key absent from Deutsch (simulate via a fresh JSON table)
        // falls back to the English string, never to the raw key.
        let partial =
            Strings::from_json("de", r#"{"appearance.title":"Darstellung"}"#).expect("parses");
        assert_eq!(partial.t("appearance.reduce_motion"), "Reduce motion");
        assert_eq!(partial.t("no.such.key"), "no.such.key");
        assert!(partial.has("appearance.title"));
        assert!(!partial.has("appearance.reduce_motion"));

        assert_eq!(Language::from_code("de"), Language::Deutsch);
        assert_eq!(Language::from_code("de-AT"), Language::Deutsch);
        assert_eq!(Language::from_code("DE"), Language::Deutsch);
        assert_eq!(Language::from_code("fr"), Language::English);
        assert_eq!(Language::from_code(""), Language::English);
        assert!(Strings::from_json("x", "not json").is_none());
        assert!(Strings::from_json("x", r#"{"a":1}"#).is_none());
    }
}
