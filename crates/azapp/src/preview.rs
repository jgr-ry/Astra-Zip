//! Quick Look: turn the first bytes of an entry into something the UI can show.

use base64::Engine;
use serde::Serialize;

pub const TEXT_LIMIT: u64 = 1 << 20;
pub const IMAGE_LIMIT: u64 = 24 << 20;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub kind: &'static str,
    pub mime: String,
    pub text: Option<String>,
    pub data_url: Option<String>,
    pub hex: Option<String>,
    pub size: u64,
    pub truncated: bool,
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

pub fn image_mime(name: &str) -> Option<&'static str> {
    Some(match ext(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        _ => return None,
    })
}

pub fn limit_for(name: &str) -> u64 {
    if image_mime(name).is_some() {
        IMAGE_LIMIT
    } else {
        TEXT_LIMIT
    }
}

pub fn build(name: &str, size: u64, data: Vec<u8>) -> Preview {
    let truncated = (data.len() as u64) < size;
    if let Some(mime) = image_mime(name) {
        if !truncated {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
            return Preview { kind: "image", mime: mime.into(), text: None, data_url: Some(format!("data:{mime};base64,{b64}")), hex: None, size, truncated };
        }
    }
    // Text when it decodes as UTF-8 (allowing a cut multi-byte char at the end)
    // and has no NUL bytes in its first part.
    let probe = &data[..data.len().min(8192)];
    let looks_text = !probe.contains(&0);
    if looks_text {
        let text = match std::str::from_utf8(&data) {
            Ok(s) => Some(s.to_string()),
            Err(e) if truncated && e.valid_up_to() + 4 >= data.len() => Some(String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned()),
            // Latin-1 / Windows-1252 text files are common in old archives.
            Err(_) if probe.iter().filter(|&&b| b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t')).count() == 0 => Some(data.iter().map(|&b| b as char).collect()),
            Err(_) => None,
        };
        if let Some(text) = text {
            return Preview { kind: "text", mime: "text/plain".into(), text: Some(text), data_url: None, hex: None, size, truncated };
        }
    }
    Preview { kind: "binary", mime: "application/octet-stream".into(), text: None, data_url: None, hex: Some(hexdump(&data[..data.len().min(512)])), size, truncated: true }
}

fn hexdump(b: &[u8]) -> String {
    let mut out = String::new();
    for (i, row) in b.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", i * 16));
        for j in 0..16 {
            match row.get(j) {
                Some(x) => out.push_str(&format!("{x:02x} ")),
                None => out.push_str("   "),
            }
            if j == 7 {
                out.push(' ');
            }
        }
        out.push(' ');
        out.extend(row.iter().map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' }));
        out.push('\n');
    }
    out
}
