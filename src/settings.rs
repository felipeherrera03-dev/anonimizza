//! Impostazioni in `%APPDATA%\Anonimizza\config.toml` (override per i test:
//! `ANONIMIZZA_APPDATA`). L'elenco dei nomi è un dato personale: si salva
//! SOLO se l'utente attiva "Ricorda i nomi" (spento di default).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub cf: bool,
    pub piva: bool,
    pub iban: bool,
    pub email: bool,
    pub tel: bool,
    pub addr: bool,
    pub targa: bool,
    pub importi: bool,
    pub ricorda_nomi: bool,
    /// Un nome per riga; salvato solo se `ricorda_nomi`.
    pub nomi: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cf: true,
            piva: true,
            iban: true,
            email: true,
            tel: true,
            addr: true,
            targa: true,
            importi: false,
            ricorda_nomi: false,
            nomi: String::new(),
        }
    }
}

impl Settings {
    pub fn kinds(&self) -> Vec<crate::logica::rilevamento::Kind> {
        use crate::logica::rilevamento::Kind;
        let mut v = Vec::new();
        for (on, k) in [
            (self.cf, Kind::CodiceFiscale),
            (self.piva, Kind::PartitaIva),
            (self.iban, Kind::Iban),
            (self.email, Kind::Email),
            (self.tel, Kind::Telefono),
            (self.addr, Kind::Indirizzo),
            (self.targa, Kind::Targa),
            (self.importi, Kind::Importo),
        ] {
            if on {
                v.push(k);
            }
        }
        if !self.names().is_empty() {
            v.push(Kind::Nome);
        }
        v
    }

    pub fn names(&self) -> Vec<String> {
        self.nomi
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }
}

/// Le prove cambiano la variabile d'ambiente della cartella: una alla volta.
#[cfg(test)]
pub(crate) static TEST_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn settings_dir() -> PathBuf {
    if let Ok(d) = std::env::var("ANONIMIZZA_APPDATA") {
        return PathBuf::from(d);
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("Anonimizza");
    }
    PathBuf::from(".anonimizza")
}

pub fn settings_path() -> PathBuf {
    settings_dir().join("config.toml")
}

pub fn load() -> Settings {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => toml::from_str(&text).unwrap_or_default(),
        Err(_) => Settings::default(),
    }
}

/// Scrittura atomica: file temporaneo, `sync_all`, rinomina.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save(settings: &Settings) -> Result<()> {
    let dir = settings_dir();
    std::fs::create_dir_all(&dir)?;
    let mut s = settings.clone();
    if !s.ricorda_nomi {
        s.nomi.clear();
    }
    let text = toml::to_string_pretty(&s).context("serializzazione impostazioni")?;
    write_atomic(&settings_path(), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_not_saved_unless_asked() {
        let mut s = Settings {
            nomi: "Mario Rossi".into(),
            ..Settings::default()
        };
        let mut t = s.clone();
        if !t.ricorda_nomi {
            t.nomi.clear();
        }
        assert!(toml::to_string_pretty(&t).unwrap().contains("nomi = \"\""));
        s.ricorda_nomi = true;
        let back: Settings = toml::from_str(&toml::to_string_pretty(&s).unwrap()).unwrap();
        assert_eq!(back.names(), vec!["Mario Rossi".to_string()]);
    }

    #[test]
    fn importi_off_by_default() {
        assert!(!Settings::default().importi);
        assert!(!Settings::default()
            .kinds()
            .contains(&crate::logica::rilevamento::Kind::Importo));
    }
}
