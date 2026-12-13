use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Language {
    #[default]
    En = 0,
    Fr = 1,
    Es = 2,
    Zh = 3,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::En, Language::Fr, Language::Es, Language::Zh];

    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Fr => "FR",
            Self::Es => "ES",
            Self::Zh => "ZH",
        }
    }

    #[inline]
    pub const fn iso(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Zh => "zh",
        }
    }

    #[inline]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::Zh => "中文 (简体)",
        }
    }

    #[inline]
    const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::En,
            1 => Self::Fr,
            2 => Self::Es,
            3 => Self::Zh,
            _ => Self::En,
        }
    }

    pub fn from_locale_tag(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return None;
        }
        // Strip POSIX encoding (.UTF-8) and modifiers (@euro)
        let base = trimmed.split(['.', '@']).next().unwrap_or("").trim();
        let primary = base
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        match primary.as_str() {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            "es" => Some(Self::Es),
            "zh" => Some(Self::Zh),
            _ => None,
        }
    }

    pub fn detect_system() -> Self {
        #[cfg(unix)]
        let vars = ["LC_ALL", "LC_MESSAGES", "LANG"];
        #[cfg(not(unix))]
        let vars = ["LANG"];

        for var in vars {
            if let Ok(value) = std::env::var(var) {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(lang) = Self::from_locale_tag(trimmed) {
                    return lang;
                }
                // POSIX LC_ALL=C / POSIX explicitly overrides lower-precedence vars.
                if var == "LC_ALL" {
                    return Self::En;
                }
            }
        }
        Self::En
    }
}

static ACTIVE_LANGUAGE: AtomicU8 = AtomicU8::new(Language::En as u8);

#[inline]
pub fn current_language() -> Language {
    Language::from_u8(ACTIVE_LANGUAGE.load(Ordering::Acquire))
}

#[inline]
pub fn set_language(lang: Language) {
    ACTIVE_LANGUAGE.store(lang as u8, Ordering::Release);
}

include!(concat!(env!("OUT_DIR"), "/translations.rs"));

#[inline]
pub fn tr(key: TextKey) -> &'static str {
    tr_lang(current_language(), key)
}

pub fn tr_fmt(key: TextKey, args: &[(&str, &str)]) -> String {
    tr_lang_fmt(current_language(), key, args)
}

pub fn tr_lang_fmt(lang: Language, key: TextKey, args: &[(&str, &str)]) -> String {
    format_template(tr_lang(lang, key), args)
}

fn format_template(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(stripped) = after_open.strip_prefix('{') {
            out.push('{');
            rest = stripped;
            continue;
        }
        if let Some(close) = after_open.find('}') {
            let name = &after_open[..close];
            if let Some((_, val)) = args.iter().find(|(k, _)| *k == name) {
                out.push_str(val);
            } else {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            rest = &after_open[close + 1..];
        } else {
            out.push('{');
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_locale_tag_parses_standard_variants() {
        assert_eq!(Language::from_locale_tag("en"), Some(Language::En));
        assert_eq!(Language::from_locale_tag("en_US"), Some(Language::En));
        assert_eq!(Language::from_locale_tag("en-GB.UTF-8"), Some(Language::En));

        assert_eq!(Language::from_locale_tag("fr"), Some(Language::Fr));
        assert_eq!(Language::from_locale_tag("fr-CA"), Some(Language::Fr));
        assert_eq!(Language::from_locale_tag("fr_FR@euro"), Some(Language::Fr));

        assert_eq!(Language::from_locale_tag("es"), Some(Language::Es));
        assert_eq!(Language::from_locale_tag("es_AR.UTF-8"), Some(Language::Es));
        assert_eq!(Language::from_locale_tag("es-419"), Some(Language::Es));

        assert_eq!(Language::from_locale_tag("zh"), Some(Language::Zh));
        assert_eq!(Language::from_locale_tag("zh_CN"), Some(Language::Zh));
        assert_eq!(Language::from_locale_tag("zh-Hans"), Some(Language::Zh));
        assert_eq!(Language::from_locale_tag("zh_CN.UTF-8"), Some(Language::Zh));

        assert_eq!(Language::from_locale_tag(""), None);
        assert_eq!(Language::from_locale_tag("C"), None);
        assert_eq!(Language::from_locale_tag("POSIX"), None);
        assert_eq!(Language::from_locale_tag("de_DE.UTF-8"), None);
    }

    #[test]
    fn set_and_current_language_roundtrip() {
        let previous = current_language();
        for lang in Language::ALL {
            set_language(lang);
            assert_eq!(current_language(), lang);
        }
        set_language(previous);
    }

    #[test]
    fn all_keys_non_empty_for_all_languages() {
        assert!(!ALL_KEYS.is_empty());
        for &key in ALL_KEYS {
            for lang in Language::ALL {
                let text = tr_lang(lang, key);
                assert!(
                    !text.trim().is_empty(),
                    "empty translation for key {key:?} in {lang:?}"
                );
            }
        }
    }

    #[test]
    fn tr_fmt_substitutes_placeholders() {
        assert_eq!(
            tr_lang_fmt(
                Language::En,
                TextKey::StatusLanguageChanged,
                &[("lang", "English")]
            ),
            "Language changed to English"
        );
        assert_eq!(
            tr_lang_fmt(
                Language::Fr,
                TextKey::StatusLanguageChanged,
                &[("lang", "Français")]
            ),
            "Langue modifiée en Français"
        );
        assert_eq!(
            tr_lang_fmt(
                Language::Es,
                TextKey::StatusLanguageChanged,
                &[("lang", "Español")]
            ),
            "Idioma cambiado a Español"
        );
        assert_eq!(
            tr_lang_fmt(
                Language::Zh,
                TextKey::StatusLanguageChanged,
                &[("lang", "中文 (简体)")]
            ),
            "语言已更改为 中文 (简体)"
        );

        let previous = current_language();
        set_language(Language::Es);
        assert_eq!(tr(TextKey::MenuFile), "Archivo");
        assert_eq!(
            tr_fmt(TextKey::StatusLanguageChanged, &[("lang", "Español")]),
            "Idioma cambiado a Español"
        );
        set_language(previous);
    }

    #[test]
    fn language_serde_roundtrip() {
        for lang in Language::ALL {
            let json = serde_json::to_string(&lang).expect("serialize Language");
            assert_eq!(json, format!("\"{}\"", lang.iso()));
            let parsed: Language = serde_json::from_str(&json).expect("deserialize Language");
            assert_eq!(parsed, lang);
        }
        assert_eq!(Language::default(), Language::En);
    }
}
