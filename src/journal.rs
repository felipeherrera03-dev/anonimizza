//! Registro delle creazioni: una riga JSON per operazione in
//! `%APPDATA%\Anonimizza\journal.jsonl`. Anonimizza crea solo copie nuove
//! (mai tocca gli originali): il registro elenca i file creati, così
//! "Annulla ultima operazione" può rimuoverli. Il registro contiene solo
//! percorsi e numeri: mai il testo trovato né quello oscurato.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub ts_secs: u64,
    pub action: String,
    pub paths: Vec<PathBuf>,
    /// Dimensione e data di ogni file al salvataggio (voci vecchie: vuoto).
    #[serde(default)]
    pub stamps: Vec<Option<(u64, u64)>>,
}

/// (dimensione, data di modifica in ms): "Annulla" non cancella file cambiati dopo.
fn impronta(p: &std::path::Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(p).ok()?;
    let ms = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis();
    Some((m.len(), u64::try_from(ms).ok()?))
}

pub fn journal_path() -> PathBuf {
    crate::settings::settings_dir().join("journal.jsonl")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn record(action: &str, paths: &[PathBuf]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(crate::settings::settings_dir())?;
    let entry = JournalEntry {
        ts_secs: now_secs(),
        action: action.to_string(),
        paths: paths.to_vec(),
        stamps: paths.iter().map(|p| impronta(p)).collect(),
    };
    let line = serde_json::to_string(&entry)? + "\n";
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(journal_path())?;
    f.write_all(line.as_bytes())?;
    f.sync_all()?;
    Ok(())
}

pub fn read_all() -> Vec<JournalEntry> {
    match std::fs::read_to_string(journal_path()) {
        Ok(text) => text
            .lines()
            .filter_map(|l| serde_json::from_str::<JournalEntry>(l).ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Annulla l'ultima operazione: rimuove le copie create (solo quelle
/// elencate) e riscrive il registro senza l'ultima riga.
pub fn undo_last() -> Result<Vec<PathBuf>> {
    let path = journal_path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let Some(last) = lines.last() else {
        return Ok(Vec::new());
    };
    let entry: JournalEntry = serde_json::from_str(last).context("registro illeggibile")?;
    let (mut removed, mut changed) = (Vec::new(), Vec::new());
    for (i, p) in entry.paths.iter().enumerate() {
        // solo copie create da Anonimizza: il registro e' un file modificabile
        let is_copy = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("_anonimizzato"));
        if is_copy && p.is_file() {
            if matches!(entry.stamps.get(i), Some(Some(s)) if impronta(p) != Some(*s)) {
                changed.push(p.clone());
                continue;
            }
            std::fs::remove_file(p).with_context(|| {
                format!(
                    "non riesco a eliminare {}: è aperto in un altro programma? Chiudilo e riprova",
                    p.display()
                )
            })?;
            removed.push(p.clone());
        }
    }
    let remaining = lines[..lines.len() - 1].join("\n");
    if remaining.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else {
        crate::settings::write_atomic(&path, (remaining + "\n").as_bytes())?;
    }
    if let Some(c) = changed.first() {
        anyhow::bail!(
            "{} è stato modificato dopo la creazione: non l'ho cancellato.",
            c.display()
        );
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_undo_in_temp_dir() {
        let _env = crate::settings::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("anonimizza_journal_{}", std::process::id()));
        std::env::set_var("ANONIMIZZA_APPDATA", &dir);
        let created = dir.join("copia_anonimizzato.txt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&created, b"x").unwrap();
        record("anonimizzazione", std::slice::from_ref(&created)).unwrap();
        let removed = undo_last().unwrap();
        assert_eq!(removed, vec![created.clone()]);
        assert!(!created.exists());
        // un file modificato dopo il salvataggio non si cancella
        std::fs::write(&created, b"x").unwrap();
        record("anonimizzazione", std::slice::from_ref(&created)).unwrap();
        std::fs::write(&created, b"modificato dall'utente").unwrap();
        assert!(undo_last().is_err());
        assert!(created.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
