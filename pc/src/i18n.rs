//! Localize UI strings only. Profile fields, rules and provider messages remain untouched.
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    OnceLock,
};
static ENGLISH: AtomicBool = AtomicBool::new(false);
static TRANSLATIONS: OnceLock<HashMap<String, String>> = OnceLock::new();
const CATALOG: &str = include_str!("../../locales/en.json");

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}
fn use_english(code: &str, lang_id: u16) -> bool {
    match code {
        "en" => true,
        "ru" => false,
        _ => lang_id & 0x3ff != 0x19,
    }
}
pub fn select(code: &str) {
    let lang_id = if cfg!(test) {
        0x419
    } else {
        unsafe { GetUserDefaultUILanguage() }
    };
    ENGLISH.store(use_english(code, lang_id), Ordering::Relaxed);
}
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn tr(ru: &'static str) -> &'static str {
    if !english() {
        return ru;
    }
    TRANSLATIONS
        .get_or_init(|| serde_json::from_str(CATALOG).unwrap_or_default())
        .get(ru)
        .map(String::as_str)
        .unwrap_or(ru)
}
pub fn message(key: &'static str, args: &[String]) -> String {
    interpolate(tr(key), args)
}
// Expand only template slots, never braces in a server name or error message.
fn interpolate(template: &str, args: &[String]) -> String {
    let mut result = String::new();
    let mut rest = template;
    while let Some((head, tail)) = rest.split_once('{') {
        result.push_str(head);
        if let Some((n, r)) = tail.split_once('}') {
            if let Some(value) = n.parse::<usize>().ok().and_then(|i| args.get(i)) {
                result.push_str(value);
                rest = r;
                continue;
            }
        }
        result.push('{');
        rest = tail;
    }
    result.push_str(rest);
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_language_and_manual_override() {
        assert!(!use_english("", 0x0419));
        assert!(use_english("", 0x0409));
        assert!(use_english("en", 0x419));
        assert!(!use_english("ru", 0x409));
    }
    #[test]
    fn templates_match() {
        let dict: HashMap<String, String> = serde_json::from_str(CATALOG).unwrap();
        assert_eq!(dict["Маршруты"], "Routes");
        assert_eq!(
            interpolate("{1} {0}", &["A".into(), "B{0}".into()]),
            "B{0} A"
        );
        for (ru, en) in dict {
            assert!(!en.trim().is_empty());
            for slot in ["{0}", "{1}", "{2}", "{3}", "%.1f", "%.2f", "\0"] {
                assert_eq!(ru.matches(slot).count(), en.matches(slot).count(), "{ru}");
            }
        }
    }
}
