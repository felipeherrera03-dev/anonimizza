//! Font PDF: da codice di carattere a testo Unicode e larghezza.
//! Fonti, in ordine: `ToUnicode`, codifica semplice (WinAnsi + Differences),
//! larghezze `/Widths`, `/W` (CID) o tabella Helvetica/Courier di riserva.

use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::HashMap;

pub const MAX_STREAM: usize = 32 * 1024 * 1024;

#[derive(Debug, Default, Clone)]
pub struct FontInfo {
    pub two_byte: bool,
    pub widths: HashMap<u32, f64>,
    pub default_w: f64,
    pub to_unicode: HashMap<u32, String>,
    pub simple: Vec<Option<char>>,
    pub ascent: f64,
    pub descent: f64,
    pub has_to_unicode: bool,
}

pub const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

const CP1252_HIGH: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
    '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}',
    'ž', 'Ÿ',
];

fn winansi(code: u32) -> Option<char> {
    match code {
        32..=126 => char::from_u32(code),
        0x80..=0x9F => Some(CP1252_HIGH[(code - 0x80) as usize]).filter(|c| *c != '\u{FFFD}'),
        0xA0..=0xFF => char::from_u32(code),
        _ => None,
    }
}

pub fn num(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

fn glyph_name_char(name: &str) -> Option<char> {
    if name.chars().count() == 1 {
        return name.chars().next();
    }
    if let Some(h) = name.strip_prefix("uni") {
        if h.len() == 4 {
            return u32::from_str_radix(h, 16).ok().and_then(char::from_u32);
        }
    }
    let fixed = match name {
        "space" => ' ',
        "hyphen" | "minus" => '-',
        "period" => '.',
        "comma" => ',',
        "colon" => ':',
        "semicolon" => ';',
        "at" => '@',
        "slash" => '/',
        "backslash" => '\\',
        "underscore" => '_',
        "parenleft" => '(',
        "parenright" => ')',
        "plus" => '+',
        "equal" => '=',
        "percent" => '%',
        "ampersand" => '&',
        "numbersign" => '#',
        "dollar" => '$',
        "asterisk" => '*',
        "bracketleft" => '[',
        "bracketright" => ']',
        "quotesingle" | "quoteright" => '\'',
        "quotedbl" => '"',
        "exclam" => '!',
        "question" => '?',
        "less" => '<',
        "greater" => '>',
        "Euro" | "euro" => '€',
        "zero" => '0',
        "one" => '1',
        "two" => '2',
        "three" => '3',
        "four" => '4',
        "five" => '5',
        "six" => '6',
        "seven" => '7',
        "eight" => '8',
        "nine" => '9',
        "ntilde" => 'ñ',
        "ccedilla" => 'ç',
        "Ccedilla" => 'Ç',
        "degree" => '°',
        "endash" => '–',
        "emdash" => '—',
        _ => '\0',
    };
    if fixed != '\0' {
        return Some(fixed);
    }
    let mut it = name.chars();
    let base = it.next()?;
    let rest: String = it.collect();
    let table: &[(&str, &str, &str)] = &[
        ("grave", "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ("acute", "aeiouAEIOU", "áéíóúÁÉÍÓÚ"),
        ("circumflex", "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ("dieresis", "aeiouAEIOU", "äëïöüÄËÏÖÜ"),
    ];
    for (suffix, from, to) in table {
        if rest == *suffix {
            let pos = from.chars().position(|c| c == base)?;
            return to.chars().nth(pos);
        }
    }
    None
}

fn utf16_hex(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| {
            if c.len() == 2 {
                ((c[0] as u16) << 8) | c[1] as u16
            } else {
                c[0] as u16
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

fn hex_to_bytes(h: &str) -> Vec<u8> {
    let h: Vec<u8> = h.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    h.chunks(2)
        .map(|p| {
            let s = std::str::from_utf8(p).unwrap_or("0");
            u8::from_str_radix(s, 16).unwrap_or(0)
        })
        .collect()
}

fn code_of(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |a, b| (a << 8) | *b as u32)
}

/// Legge `bfchar` e `bfrange` di una CMap ToUnicode.
pub fn parse_to_unicode(data: &[u8]) -> HashMap<u32, String> {
    let text = String::from_utf8_lossy(data);
    let mut map = HashMap::new();
    // Tokenizzazione elementare: <hex>, [, ], parole.
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_hex = false;
    for ch in text.chars() {
        if in_hex {
            if ch == '>' {
                toks.push(format!("<{cur}>"));
                cur.clear();
                in_hex = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '<' => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
                in_hex = true;
            }
            '[' | ']' => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
                toks.push(ch.to_string());
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    let hex = |t: &str| -> Option<Vec<u8>> {
        t.strip_prefix('<')
            .and_then(|x| x.strip_suffix('>'))
            .map(hex_to_bytes)
    };
    let mut i = 0;
    while i < toks.len() && map.len() < 300_000 {
        match toks[i].as_str() {
            "beginbfchar" => {
                i += 1;
                while i + 1 < toks.len() && toks[i] != "endbfchar" {
                    if let (Some(s), Some(d)) = (hex(&toks[i]), hex(&toks[i + 1])) {
                        map.insert(code_of(&s), utf16_hex(&d));
                    }
                    i += 2;
                }
            }
            "beginbfrange" => {
                i += 1;
                while i + 2 < toks.len() && toks[i] != "endbfrange" && map.len() < 300_000 {
                    let (Some(lo), Some(hi)) = (hex(&toks[i]), hex(&toks[i + 1])) else {
                        i += 1;
                        continue;
                    };
                    let (lo, hi) = (code_of(&lo), code_of(&hi));
                    if toks[i + 2] == "[" {
                        let mut k = i + 3;
                        let mut c = lo;
                        while k < toks.len() && toks[k] != "]" {
                            if let Some(d) = hex(&toks[k]) {
                                if c <= hi {
                                    map.insert(c, utf16_hex(&d));
                                }
                            }
                            c += 1;
                            k += 1;
                        }
                        i = k + 1;
                    } else {
                        if let Some(d) = hex(&toks[i + 2]) {
                            let base = utf16_hex(&d);
                            if hi >= lo && hi - lo < 65536 {
                                for c in lo..=hi {
                                    let mut chars: Vec<char> = base.chars().collect();
                                    if let Some(last) = chars.last_mut() {
                                        *last = char::from_u32(*last as u32 + (c - lo))
                                            .unwrap_or('\u{FFFD}');
                                    }
                                    map.insert(c, chars.into_iter().collect());
                                }
                            }
                        }
                        i += 3;
                    }
                }
            }
            _ => i += 1,
        }
    }
    map
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

pub fn stream_bytes(doc: &Document, o: &Object) -> Option<Vec<u8>> {
    match deref(doc, o) {
        Object::Stream(s) => s.decompressed_content_with_limit(MAX_STREAM).ok(),
        _ => None,
    }
}

impl FontInfo {
    pub fn load(doc: &Document, font: &Dictionary) -> FontInfo {
        let subtype = font
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .unwrap_or(b"");
        let mut f = FontInfo {
            default_w: 500.0,
            ascent: 0.85,
            descent: -0.25,
            ..Default::default()
        };
        if let Ok(tu) = font.get(b"ToUnicode") {
            if let Some(data) = stream_bytes(doc, tu) {
                f.to_unicode = parse_to_unicode(&data);
                f.has_to_unicode = !f.to_unicode.is_empty();
            }
        }
        let mut desc_dict: Option<&Dictionary> = font
            .get(b"FontDescriptor")
            .ok()
            .and_then(|o| deref(doc, o).as_dict().ok());
        if subtype == b"Type0" {
            f.two_byte = true;
            f.default_w = 1000.0;
            let desc_font = font
                .get(b"DescendantFonts")
                .ok()
                .and_then(|o| deref(doc, o).as_array().ok())
                .and_then(|a| a.first())
                .and_then(|o| deref(doc, o).as_dict().ok());
            if let Some(d) = desc_font {
                if let Some(dw) = d.get(b"DW").ok().and_then(num) {
                    f.default_w = dw;
                }
                if let Ok(w) = d.get(b"W") {
                    if let Ok(arr) = deref(doc, w).as_array() {
                        parse_cid_widths(doc, arr, &mut f.widths);
                    }
                }
                desc_dict = d
                    .get(b"FontDescriptor")
                    .ok()
                    .and_then(|o| deref(doc, o).as_dict().ok());
            }
        } else {
            f.simple = (0..256u32).map(winansi).collect();
            let enc = font.get(b"Encoding").ok().map(|o| deref(doc, o));
            if let Some(Object::Dictionary(ed)) = enc {
                if let Ok(diffs) = ed.get(b"Differences").map(|o| deref(doc, o)) {
                    if let Ok(arr) = diffs.as_array() {
                        let mut code = 0usize;
                        for item in arr {
                            match deref(doc, item) {
                                Object::Integer(n) => code = (*n).max(0) as usize,
                                Object::Name(n) => {
                                    let name = String::from_utf8_lossy(n);
                                    if code < 256 {
                                        f.simple[code] = glyph_name_char(&name);
                                    }
                                    code += 1;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            let first = font.get(b"FirstChar").ok().and_then(num).unwrap_or(0.0) as u32;
            let scale = if subtype == b"Type3" {
                font.get(b"FontMatrix")
                    .ok()
                    .and_then(|o| deref(doc, o).as_array().ok())
                    .and_then(|a| a.first())
                    .and_then(num)
                    .unwrap_or(0.001)
                    * 1000.0
            } else {
                1.0
            };
            if let Ok(w) = font.get(b"Widths") {
                if let Ok(arr) = deref(doc, w).as_array() {
                    for (i, v) in arr.iter().enumerate() {
                        if let Some(x) = num(deref(doc, v)) {
                            f.widths.insert(first + i as u32, x * scale);
                        }
                    }
                }
            }
            if f.widths.is_empty() {
                let base = font
                    .get(b"BaseFont")
                    .ok()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).to_lowercase())
                    .unwrap_or_default();
                for c in 32u32..=126 {
                    let w = if base.contains("courier") {
                        600.0
                    } else if base.contains("times") {
                        HELV[(c - 32) as usize] as f64 * 0.92
                    } else {
                        HELV[(c - 32) as usize] as f64
                    };
                    f.widths.insert(c, w);
                }
            }
        }
        if let Some(d) = desc_dict {
            if let Some(a) = d.get(b"Ascent").ok().and_then(num) {
                if a != 0.0 {
                    f.ascent = (a / 1000.0).clamp(0.6, 1.1);
                }
            }
            if let Some(a) = d.get(b"Descent").ok().and_then(num) {
                if a != 0.0 {
                    f.descent = (a / 1000.0).clamp(-0.4, -0.1);
                }
            }
            if let Some(mw) = d.get(b"MissingWidth").ok().and_then(num) {
                if !f.two_byte {
                    f.default_w = mw;
                }
            }
        }
        f
    }

    pub fn width(&self, code: u32) -> f64 {
        self.widths.get(&code).copied().unwrap_or(self.default_w)
    }

    /// Testo Unicode del codice; `None` se non decifrabile.
    pub fn unicode(&self, code: u32) -> Option<String> {
        if let Some(s) = self.to_unicode.get(&code) {
            return Some(s.clone());
        }
        if self.two_byte {
            return None;
        }
        self.simple
            .get(code as usize)
            .copied()
            .flatten()
            .map(|c| c.to_string())
    }
}

fn parse_cid_widths(doc: &Document, arr: &[Object], out: &mut HashMap<u32, f64>) {
    let mut i = 0;
    while i < arr.len() {
        let Some(first) = num(deref(doc, &arr[i])) else {
            i += 1;
            continue;
        };
        match arr.get(i + 1).map(|o| deref(doc, o)) {
            Some(Object::Array(ws)) => {
                for (k, w) in ws.iter().enumerate() {
                    if let Some(x) = num(deref(doc, w)) {
                        out.insert(first as u32 + k as u32, x);
                    }
                }
                i += 2;
            }
            Some(o) => {
                let last = num(o).unwrap_or(first);
                let w = arr
                    .get(i + 2)
                    .and_then(|o| num(deref(doc, o)))
                    .unwrap_or(1000.0);
                if last >= first && last - first < 70000.0 {
                    for c in first as u32..=last as u32 {
                        out.insert(c, w);
                    }
                }
                i += 3;
            }
            None => break,
        }
    }
}

/// Carica (con cache) i font di una risorsa; chiave = id oggetto o hash nome.
pub fn font_id(o: &Object) -> Option<ObjectId> {
    match o {
        Object::Reference(id) => Some(*id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmap_bfchar_and_range() {
        let cmap = b"1 begincodespacerange <0000> <FFFF> endcodespacerange\n\
            2 beginbfchar <0003> <0020> <0004> <00660069> endbfchar\n\
            1 beginbfrange <0010> <0012> <0041> endbfrange\n\
            1 beginbfrange <0020> <0021> [<0061> <0062>] endbfrange";
        let m = parse_to_unicode(cmap);
        assert_eq!(m[&3], " ");
        assert_eq!(m[&4], "fi");
        assert_eq!(m[&0x10], "A");
        assert_eq!(m[&0x12], "C");
        assert_eq!(m[&0x21], "b");
    }

    #[test]
    fn glyph_names() {
        assert_eq!(glyph_name_char("agrave"), Some('à'));
        assert_eq!(glyph_name_char("Eacute"), Some('É'));
        assert_eq!(glyph_name_char("at"), Some('@'));
        assert_eq!(glyph_name_char("uni20AC"), Some('€'));
    }
}
