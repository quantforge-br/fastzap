//! Interface translations shared by native surfaces (tray, menus, notifications,
//! strings injected into WhatsApp Web). Catalogs are generated from `po/*.po`
//! into `src/lib/i18n/catalogs/*.json` and embedded at build time.

use std::collections::HashMap;
use std::sync::RwLock;

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

static ACTIVE: RwLock<Option<Catalog>> = RwLock::new(None);

/// Shape written by `scripts/po2json.mjs`; plural forms are only used by the UI.
#[derive(Debug, Default, serde::Deserialize)]
struct Catalog {
    #[serde(default)]
    messages: HashMap<String, String>,
}

/// Resolve `"system"` to the OS locale, normalized to `ll_CC` form.
pub fn resolve_locale(setting: &str) -> String {
    let raw = if setting.is_empty() || setting == "system" {
        sys_locale()
    } else {
        setting.to_owned()
    };
    raw.split(['.', '@'])
        .next()
        .unwrap_or("en")
        .replace('-', "_")
}

fn sys_locale() -> String {
    locale_from(|key| std::env::var(key).ok())
}

/// gettext's order: the first `LANGUAGE` entry, unless the locale is unset or
/// `C`, then `LC_ALL`, `LC_MESSAGES` and `LANG`.
fn locale_from(var: impl Fn(&str) -> Option<String>) -> String {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|key| var(key))
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX");
    let language = locale.as_ref().and_then(|_| {
        var("LANGUAGE")?
            .split(':')
            .find(|entry| !entry.is_empty())
            .map(str::to_owned)
    });
    language.or(locale).unwrap_or_else(|| "en".into())
}

/// Pick the best catalog for a locale: exact (`pt_BR`), then language (`pt`).
pub fn catalog_for(locale: &str) -> Option<&'static str> {
    let lang = locale.split('_').next().unwrap_or(locale);
    CATALOGS
        .iter()
        .find(|(code, _)| *code == locale)
        .or_else(|| CATALOGS.iter().find(|(code, _)| *code == lang))
        .or_else(|| {
            CATALOGS
                .iter()
                .find(|(code, _)| code.split('_').next() == Some(lang))
        })
        .map(|(_, json)| *json)
}

pub fn set_language(setting: &str) {
    let locale = resolve_locale(setting);
    let catalog = catalog_for(&locale).and_then(|json| serde_json::from_str(json).ok());
    *ACTIVE.write().unwrap() = catalog;
}

pub fn available_languages() -> Vec<&'static str> {
    CATALOGS.iter().map(|(code, _)| *code).collect()
}

/// Translate an English source string; falls back to the source.
pub fn tr(source: &str) -> String {
    ACTIVE
        .read()
        .unwrap()
        .as_ref()
        .and_then(|c| c.messages.get(source))
        .filter(|t| !t.is_empty())
        .map_or_else(|| source.to_owned(), Clone::clone)
}

/// Translate the source string and fill {name} placeholders from args.
pub fn tr_args(source: &str, args: &[(&str, String)]) -> String {
    let mut text = tr(source);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_resolution() {
        assert_eq!(resolve_locale("pt_BR.UTF-8"), "pt_BR");
        assert_eq!(resolve_locale("pt-BR"), "pt_BR");
        assert_eq!(resolve_locale("sr_RS@latin"), "sr_RS");
    }

    #[test]
    fn the_system_locale_follows_gettext() {
        fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
            move |key| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_owned())
            }
        }
        assert_eq!(
            locale_from(env(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "pt_BR:en")])),
            "pt_BR"
        );
        // LANGUAGE is ignored under the C locale.
        assert_eq!(locale_from(env(&[("LANG", "C"), ("LANGUAGE", "de")])), "en");
        assert_eq!(
            locale_from(env(&[("LC_ALL", "fr_FR.UTF-8"), ("LANG", "de_DE")])),
            "fr_FR.UTF-8"
        );
    }

    #[test]
    fn untranslated_strings_fall_back_to_source() {
        set_language("xx_YY");
        assert_eq!(tr("Quit"), "Quit");
    }

    #[test]
    fn embedded_catalogs_parse() {
        assert!(available_languages().contains(&"pt_BR"));
        for (code, json) in CATALOGS {
            let catalog: Catalog = serde_json::from_str(json).unwrap();
            assert!(!catalog.messages.is_empty(), "{code}");
        }
        let pt: Catalog = serde_json::from_str(catalog_for("pt_BR").unwrap()).unwrap();
        assert_eq!(pt.messages["Quit"], "Sair");
    }
}
