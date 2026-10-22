//! The app's languages. The interface has its own full catalogue (ui/); these
//! catalogues (locales/*.json) carry what Rust shows outside the window: the
//! Explorer menu, file type names, update notices and "what's new".

use serde_json::Value;

/// Language codes, in the order Settings lists them.
pub const LANGUAGES: [&str; 7] = ["es", "en", "ca", "fr", "de", "it", "pt"];

fn catalogue(code: &str) -> &'static str {
    match code {
        "en" => include_str!("../../../locales/en.json"),
        "ca" => include_str!("../../../locales/ca.json"),
        "fr" => include_str!("../../../locales/fr.json"),
        "de" => include_str!("../../../locales/de.json"),
        "it" => include_str!("../../../locales/it.json"),
        "pt" => include_str!("../../../locales/pt.json"),
        _ => include_str!("../../../locales/es.json"),
    }
}

/// The language to use: the one chosen in Settings, else Windows' own when we
/// have it, else Spanish.
pub fn resolve(setting: &str) -> &'static str {
    if let Some(l) = LANGUAGES.iter().find(|l| **l == setting) {
        return l;
    }
    system()
}

/// The system's language, reduced to one we have ("ca-ES" → "ca", "en-GB" → "en").
pub fn system() -> &'static str {
    let tag = sys_locale::get_locale().unwrap_or_default().to_ascii_lowercase();
    let primary = tag.split(['-', '_']).next().unwrap_or("");
    // Galician and Basque speakers usually read Spanish best of ours.
    let primary = match primary {
        "gl" | "eu" => "es",
        "va" => "ca",
        p => p,
    };
    LANGUAGES.iter().find(|l| **l == primary).copied().unwrap_or("es")
}

fn walk<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(root, |v, k| v.get(k))
}

pub struct Catalog {
    root: Value,
    fallback: Value,
}

impl Catalog {
    pub fn new(code: &str) -> Self {
        let parse = |c: &str| serde_json::from_str(catalogue(c)).unwrap_or(Value::Null);
        Catalog { root: parse(code), fallback: parse("en") }
    }

    fn get(&self, path: &str) -> Option<&Value> {
        walk(&self.root, path).or_else(|| walk(&self.fallback, path))
    }

    /// A string with `{name}` placeholders filled in.
    pub fn t(&self, path: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.get(path).and_then(Value::as_str).unwrap_or(path).to_string();
        for (k, v) in args {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }

    /// A list of strings (what's new).
    pub fn list(&self, path: &str) -> Vec<String> {
        self.get(path).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &Value, prefix: &str, out: &mut Vec<String>) {
        if let Value::Object(m) = v {
            for (k, v) in m {
                let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                if v.is_object() {
                    keys(v, &p, out);
                } else {
                    out.push(p);
                }
            }
        }
    }

    #[test]
    fn every_language_has_every_key() {
        let base: Value = serde_json::from_str(catalogue("es")).unwrap();
        let mut want = Vec::new();
        keys(&base, "", &mut want);
        for code in LANGUAGES {
            let v: Value = serde_json::from_str(catalogue(code)).unwrap_or_else(|e| panic!("{code}: {e}"));
            let mut have = Vec::new();
            keys(&v, "", &mut have);
            want.sort();
            have.sort();
            assert_eq!(want, have, "{code} differs from es");
        }
    }

    #[test]
    fn current_version_has_news_in_every_language() {
        let id = format!("v{}", env!("CARGO_PKG_VERSION").replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
        for code in LANGUAGES {
            assert!(!Catalog::new(code).list(&format!("whatsNew.{id}")).is_empty(), "{code}: whatsNew.{id} missing");
        }
    }

    #[test]
    fn placeholders() {
        assert_eq!(Catalog::new("es").t("shell.fileType", &[("ext", "ZIP")]), "Archivo ZIP");
        assert_eq!(Catalog::new("de").t("shell.fileType", &[("ext", "ZIP")]), "ZIP-Archiv");
    }
}
