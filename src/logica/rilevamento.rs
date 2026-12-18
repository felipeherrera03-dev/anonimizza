//! Rilevamento locale dei dati personali: regex più validazione di
//! checksum (codice fiscale, partita IVA, IBAN). Nessuna rete, nessun modello.

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Kind {
    CodiceFiscale,
    PartitaIva,
    Iban,
    Email,
    Telefono,
    Indirizzo,
    Targa,
    Importo,
    Nome,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::CodiceFiscale,
        Kind::PartitaIva,
        Kind::Iban,
        Kind::Email,
        Kind::Telefono,
        Kind::Indirizzo,
        Kind::Targa,
        Kind::Importo,
        Kind::Nome,
    ];

    /// Chiave i18n (`kind_*`).
    pub fn key(self) -> &'static str {
        match self {
            Kind::CodiceFiscale => "kind_cf",
            Kind::PartitaIva => "kind_piva",
            Kind::Iban => "kind_iban",
            Kind::Email => "kind_email",
            Kind::Telefono => "kind_tel",
            Kind::Indirizzo => "kind_addr",
            Kind::Targa => "kind_targa",
            Kind::Importo => "kind_importo",
            Kind::Nome => "kind_nome",
        }
    }

    /// Ordine di precedenza quando due trovati si sovrappongono (0 = vince).
    fn priority(self) -> u8 {
        match self {
            Kind::Nome => 0,
            Kind::Iban => 1,
            Kind::Email => 2,
            Kind::CodiceFiscale => 3,
            Kind::Indirizzo => 4,
            Kind::PartitaIva => 5,
            Kind::Targa => 6,
            Kind::Telefono => 7,
            Kind::Importo => 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub kind: Kind,
    /// Offset in byte nel testo analizzato (sempre su confini di carattere).
    pub start: usize,
    pub end: usize,
}

// ---------------------------------------------------------------- checksum

/// Codice fiscale italiano (16 caratteri, omocodia ammessa).
pub fn valid_codice_fiscale(s: &str) -> bool {
    let b: Vec<char> = s.to_uppercase().chars().collect();
    if b.len() != 16 || !b.iter().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    const ODD_DIGIT: [u32; 10] = [1, 0, 5, 7, 9, 13, 15, 17, 19, 21];
    const ODD_LETTER: [u32; 26] = [
        1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24,
        23,
    ];
    let mut sum = 0u32;
    for (i, c) in b[..15].iter().enumerate() {
        let odd_pos = i % 2 == 0; // posizione 1-based dispari
        let v = if let Some(d) = c.to_digit(10) {
            if odd_pos {
                ODD_DIGIT[d as usize]
            } else {
                d
            }
        } else {
            let l = (*c as u32) - ('A' as u32);
            if odd_pos {
                ODD_LETTER[l as usize]
            } else {
                l
            }
        };
        sum += v;
    }
    let expected = (b'A' + (sum % 26) as u8) as char;
    b[15] == expected
}

/// Partita IVA italiana (11 cifre, controllo di Luhn modificato).
pub fn valid_partita_iva(s: &str) -> bool {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 11 || s.chars().count() != 11 {
        return false;
    }
    let mut sum = 0;
    for (i, v) in d.iter().enumerate().take(10) {
        if i % 2 == 0 {
            sum += v;
        } else {
            let x = v * 2;
            sum += if x > 9 { x - 9 } else { x };
        }
    }
    (10 - sum % 10) % 10 == d[10]
}

/// IBAN: lunghezza coerente, resto 1 modulo 97. Spazi ammessi.
pub fn valid_iban(s: &str) -> bool {
    let c: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if c.len() < 15 || c.len() > 34 || !c.chars().all(|x| x.is_ascii_alphanumeric()) {
        return false;
    }
    let b = c.as_bytes();
    if !(b[0].is_ascii_uppercase() && b[1].is_ascii_uppercase() && b[2].is_ascii_digit()) {
        return false;
    }
    if c.starts_with("IT") && c.len() != 27 {
        return false;
    }
    let rotated = format!("{}{}", &c[4..], &c[..4]);
    let mut rem: u32 = 0;
    for ch in rotated.chars() {
        if let Some(d) = ch.to_digit(10) {
            rem = (rem * 10 + d) % 97;
        } else {
            let v = ch as u32 - 'A' as u32 + 10;
            rem = (rem * 100 + v) % 97;
        }
    }
    rem == 1
}

// ------------------------------------------------------------- rilevatore

pub struct Detector {
    enabled: Vec<Kind>,
    re_cf: Regex,
    re_piva: Regex,
    re_iban: Regex,
    re_email: Regex,
    re_tel: Regex,
    re_addr: Regex,
    re_targa: Regex,
    re_importo: Regex,
    re_date: Regex,
    re_nomi: Option<Regex>,
}

fn name_pattern(name: &str) -> Option<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.is_empty() || name.trim().chars().count() < 3 {
        return None;
    }
    let join = |w: &[&str]| {
        w.iter()
            .map(|x| regex::escape(x))
            .collect::<Vec<_>>()
            .join(r"\s+")
    };
    let mut p = join(&words);
    if words.len() >= 2 && words.len() <= 3 {
        let rev: Vec<&str> = words.iter().rev().copied().collect();
        p = format!("{p}|{}", join(&rev));
    }
    Some(p)
}

impl Detector {
    pub fn new(enabled: &[Kind], names: &[String]) -> Result<Detector, regex::Error> {
        let pats: Vec<String> = names.iter().filter_map(|n| name_pattern(n)).collect();
        let re_nomi = if pats.is_empty() || !enabled.contains(&Kind::Nome) {
            None
        } else {
            Some(Regex::new(&format!(r"(?i)\b(?:{})\b", pats.join("|")))?)
        };
        Ok(Detector {
            enabled: enabled.to_vec(),
            re_cf: Regex::new(
                r"(?i)\b[A-Z]{6}[0-9LMNPQRSTUV]{2}[A-EHLMPR-T][0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{3}[A-Z]\b",
            )?,
            re_piva: Regex::new(r"\b(?:IT\s?)?\d{11}\b")?,
            re_iban: Regex::new(
                r"(?i)\b[A-Z]{2}\d{2}(?:\s?[A-Z0-9]{4}){2,7}(?:\s?[A-Z0-9]{1,3})?\b",
            )?,
            re_email: Regex::new(
                r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}",
            )?,
            re_tel: Regex::new(
                r"(?:(?:\+|00)39[\s.-]?)?(?:3\d{2}[\s.-]?\d{3}[\s.-]?\d{3,4}|0\d{1,3}(?:[\s.-]?\d{2,4}){2,3})|\(0\d{1,3}\)[\s.-]?\d{5,8}|0\d{1,3}/\d{5,8}",
            )?,
            re_addr: Regex::new(
                r"\b(?i:via|viale|v\.le|piazza|p\.zza|piazzale|corso|c\.so|largo|vicolo|strada|contrada|località|loc\.)\s+(?:[\p{L}'.]+\s+){0,4}?[\p{L}'.]+,?\s*(?:(?i:n\.?|nr\.?)\s*)?\d{1,4}(?:\s?/?\s?[A-Za-z]\b)?(?:\s*[,\-–]?\s*\d{5}\s+\p{Lu}[\p{L}']+(?:\s\p{Lu}[\p{L}']+)*(?:\s*\([A-Z]{2}\))?)?",
            )?,
            re_targa: Regex::new(r"\b[A-HJ-NPR-TV-Z]{2}\s?\d{3}\s?[A-HJ-NPR-TV-Z]{2}\b")?,
            re_importo: Regex::new(
                r"(?:€|EUR)\s?\d+(?:\.\d{3})*(?:,\d{1,2})?|\d+(?:\.\d{3})*(?:,\d{1,2})?\s?(?:€|EUR\b|euro\b)|\b\d+(?:\.\d{3})*,\d{2}\b",
            )?,
            re_date: Regex::new(r"^\d{1,2}[\s.-]\d{1,2}[\s.-]\d{2,4}$")?,
            re_nomi,
        })
    }

    fn on(&self, k: Kind) -> bool {
        self.enabled.contains(&k)
    }

    /// Trovati non sovrapposti, ordinati per posizione.
    pub fn find(&self, text: &str) -> Vec<Match> {
        let mut cands: Vec<Match> = Vec::new();
        let mut push = |kind: Kind, s: usize, e: usize| {
            cands.push(Match {
                kind,
                start: s,
                end: e,
            })
        };
        if self.on(Kind::Nome) {
            if let Some(re) = &self.re_nomi {
                for m in re.find_iter(text) {
                    push(Kind::Nome, m.start(), m.end());
                }
            }
        }
        if self.on(Kind::Iban) {
            for m in self.re_iban.find_iter(text) {
                // La regex può includere gruppi finali in eccesso: prova
                // il match più lungo valido accorciando.
                let s = m.as_str();
                let mut end = s.len();
                while end >= 15 {
                    if s.is_char_boundary(end) && valid_iban(&s[..end]) {
                        push(Kind::Iban, m.start(), m.start() + end);
                        break;
                    }
                    end -= 1;
                }
            }
        }
        if self.on(Kind::Email) {
            for m in self.re_email.find_iter(text) {
                push(Kind::Email, m.start(), m.end());
            }
        }
        if self.on(Kind::CodiceFiscale) {
            for m in self.re_cf.find_iter(text) {
                if valid_codice_fiscale(m.as_str()) {
                    push(Kind::CodiceFiscale, m.start(), m.end());
                }
            }
        }
        if self.on(Kind::Indirizzo) {
            for m in self.re_addr.find_iter(text) {
                push(Kind::Indirizzo, m.start(), m.end());
            }
        }
        if self.on(Kind::PartitaIva) {
            for m in self.re_piva.find_iter(text) {
                let digits: String = m.as_str().chars().filter(|c| c.is_ascii_digit()).collect();
                if valid_partita_iva(&digits) {
                    push(Kind::PartitaIva, m.start(), m.end());
                }
            }
        }
        if self.on(Kind::Targa) {
            for m in self.re_targa.find_iter(text) {
                push(Kind::Targa, m.start(), m.end());
            }
        }
        if self.on(Kind::Telefono) {
            for m in self.re_tel.find_iter(text) {
                let s = m.as_str();
                let digits = s.chars().filter(|c| c.is_ascii_digit()).count();
                let before = text[..m.start()].chars().next_back();
                let after = text[m.end()..].chars().next();
                let boundary_ok = before.is_none_or(|c| !c.is_alphanumeric() && c != '/')
                    && after.is_none_or(|c| !c.is_alphanumeric() && c != '/');
                if (8..=14).contains(&digits) && boundary_ok && !self.re_date.is_match(s.trim()) {
                    push(Kind::Telefono, m.start(), m.end());
                }
            }
        }
        if self.on(Kind::Importo) {
            for m in self.re_importo.find_iter(text) {
                push(Kind::Importo, m.start(), m.end());
            }
        }
        cands.sort_by(|a, b| {
            a.kind
                .priority()
                .cmp(&b.kind.priority())
                .then((b.end - b.start).cmp(&(a.end - a.start)))
        });
        let mut accepted: Vec<Match> = Vec::new();
        for c in cands {
            if !accepted.iter().any(|a| c.start < a.end && a.start < c.end) {
                accepted.push(c);
            }
        }
        accepted.sort_by_key(|m| m.start);
        accepted
    }
}

/// Forma normalizzata per i controlli finali: minuscolo, solo alfanumerici.
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Detector {
        Detector::new(&Kind::ALL, &["Mario Rossi".to_string()]).unwrap()
    }

    #[test]
    fn codice_fiscale_checksum() {
        assert!(valid_codice_fiscale("RSSMRA85T10A562S"));
        assert!(!valid_codice_fiscale("RSSMRA85T10A562X"));
        assert!(!valid_codice_fiscale("RSSMRA85T10A562"));
        // omocodia: cifre sostituite da lettere, controllo ricalcolato
    }

    #[test]
    fn partita_iva_checksum() {
        assert!(valid_partita_iva("12345678903"));
        assert!(!valid_partita_iva("12345678904"));
        assert!(!valid_partita_iva("1234567890"));
    }

    #[test]
    fn iban_checksum() {
        assert!(valid_iban("IT60X0542811101000000123456"));
        assert!(valid_iban("IT60 X054 2811 1010 0000 0123 456"));
        assert!(!valid_iban("IT60X0542811101000000123457"));
        assert!(valid_iban("DE89370400440532013000"));
        assert!(!valid_iban("DE89370400440532013001"));
    }

    #[test]
    fn detects_each_kind() {
        let d = all();
        let t = "Sig. Mario Rossi, CF RSSMRA85T10A562S, P.IVA 12345678903, \
                 IBAN IT60 X054 2811 1010 0000 0123 456, mail mario.rossi@example.it, \
                 tel 333 1234567, Via Giuseppe Garibaldi, 45/A, 20121 Milano (MI), \
                 targa AB123CD, importo € 1.250,00.";
        let found: Vec<(Kind, &str)> = d
            .find(t)
            .iter()
            .map(|m| (m.kind, &t[m.start..m.end]))
            .collect();
        let has = |k: Kind, s: &str| found.iter().any(|(kk, x)| *kk == k && x.contains(s));
        assert!(has(Kind::Nome, "Mario Rossi"));
        assert!(has(Kind::CodiceFiscale, "RSSMRA85T10A562S"));
        assert!(has(Kind::PartitaIva, "12345678903"));
        assert!(has(Kind::Iban, "IT60 X054 2811 1010 0000 0123 456"));
        assert!(has(Kind::Email, "mario.rossi@example.it"));
        assert!(has(Kind::Telefono, "333 1234567"));
        assert!(has(Kind::Indirizzo, "Garibaldi, 45/A, 20121 Milano (MI)"));
        assert!(has(Kind::Targa, "AB123CD"));
        assert!(has(Kind::Importo, "1.250,00"));
    }

    #[test]
    fn amounts_without_euro_sign() {
        // Preventivi: "Totale 1.322,50" e "€/ora 38,00 =" non hanno il simbolo accanto al numero.
        let d = all();
        let t =
            "6 operai x 4,5 = ore 27,00 x €/ora 38,00 = 1.027,50\nTotale 1.322,50\nTotale  860,00";
        let found: Vec<&str> = d.find(t).iter().map(|m| &t[m.start..m.end]).collect();
        for v in ["38,00", "1.027,50", "1.322,50", "860,00"] {
            assert!(found.contains(&v), "{v} non trovato: {found:?}");
        }
    }

    #[test]
    fn rejects_invalid_checksums_and_dates() {
        let d = Detector::new(&Kind::ALL, &[]).unwrap();
        let t =
            "CF RSSMRA85T10A562X piva 12345678904 iban IT60X0542811101000000123457 data 01-02-2024";
        let found = d.find(t);
        assert!(
            found.iter().all(|m| !matches!(
                m.kind,
                Kind::CodiceFiscale | Kind::PartitaIva | Kind::Iban | Kind::Telefono
            )),
            "{found:?}"
        );
    }

    #[test]
    fn name_reversed_and_case() {
        let d = Detector::new(&[Kind::Nome], &["Mario Rossi".into()]).unwrap();
        assert_eq!(d.find("ROSSI mario e Mario  Rossi").len(), 2);
    }

    #[test]
    fn iban_has_priority_over_phone_and_piva() {
        let d = all();
        let t = "IT60X0542811101000000123456";
        let f = d.find(t);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].kind, Kind::Iban);
    }

    #[test]
    fn detector_builds() {
        // ogni pattern compila: un pattern errato troverebbe sempre zero
        let d = all();
        assert!(!d.find("a@b.it").is_empty());
    }
}
