//! Testi dell'interfaccia da JSON incorporati (`it.json` / `en.json`).
//! La lingua segue `ANONIMIZZA_LANG` (`en`/`it`), altrimenti italiano.

use std::collections::HashMap;
use std::sync::OnceLock;

static IT: &str = include_str!("i18n/it.json");
static EN: &str = include_str!("i18n/en.json");

fn dict() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let lang = std::env::var("ANONIMIZZA_LANG").unwrap_or_else(|_| "it".to_string());
        let src = if lang.to_lowercase().starts_with("en") {
            EN
        } else {
            IT
        };
        serde_json::from_str(src).unwrap_or_default()
    })
}

/// Traduzione per chiave; se manca, restituisce la chiave stessa.
pub fn t(key: &str) -> String {
    dict().get(key).cloned().unwrap_or_else(|| key.to_string())
}

/// Come `t`, sostituendo `{0}`, `{1}`… con gli argomenti.
pub fn tf(key: &str, args: &[&str]) -> String {
    let mut s = t(key);
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn italian_strings_present() {
        assert!(t("app_title").contains("Anonimizza"));
        assert_eq!(tf("found_n", &["3"]), "3 trovati");
    }

    #[test]
    fn en_has_same_keys_as_it() {
        let it: HashMap<String, String> = serde_json::from_str(IT).unwrap();
        let en: HashMap<String, String> = serde_json::from_str(EN).unwrap();
        let mut a: Vec<_> = it.keys().collect();
        let mut b: Vec<_> = en.keys().collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
}
