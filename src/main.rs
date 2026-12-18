//! Anonimizza: programma principale.
//!
//! Senza argomenti apre la finestra. Con file in riga di comando da terminale
//! lavora in modalità testuale (script e prove) con le stesse garanzie:
//! gli originali non vengono mai toccati, mai rete. Dalla riga di comando i
//! dati trovati sono mostrati mascherati (la console può finire in un log).
//!
//!   anonimizza                              finestra
//!   anonimizza <file...> [--nome "Mario Rossi"]... [--importi] [--no-ocr]
//!              [--solo-elenco] [--register-context-menu] [--unregister-context-menu]

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anonimizza::logica::{self, rilevamento::Kind, Options};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

const MENU_EXTS: [&str; 5] = ["pdf", "docx", "png", "jpg", "jpeg"];

fn usage() {
    eprintln!(
        "Anonimizza: oscura dati personali in PDF, DOCX e immagini (mai rete).\n\n\
         Uso:\n  anonimizza                      apre la finestra\n  \
         anonimizza <file...> [opzioni]  lavora da terminale\n\n\
         Opzioni: --nome \"Mario Rossi\" (ripetibile), --importi, --no-ocr,\n  \
         --solo-elenco (non crea copie), --register-context-menu, --unregister-context-menu, --help"
    );
}

/// `reg.exe` di sistema con percorso assoluto (mai dalla cartella dell'exe o dal PATH).
fn reg_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("reg.exe")
}

/// Voce "Anonimizza con Anonimizza" in Esplora risorse (solo HKCU, per utente).
fn set_context_menu(register: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    for ext in MENU_EXTS {
        let key = format!(r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\Anonimizza");
        if register {
            let cmd_key = format!(r"{key}\command");
            let cmd = format!("\"{}\" \"%1\"", exe.display());
            for (k, v) in [
                (&key, "Anonimizza con Anonimizza"),
                (&cmd_key, cmd.as_str()),
            ] {
                let ok = std::process::Command::new(reg_exe())
                    .args(["add", k, "/ve", "/d", v, "/f"])
                    .stdout(std::process::Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if !ok {
                    return Err(format!("registrazione del menu non riuscita per .{ext}"));
                }
            }
        } else {
            let _ = std::process::Command::new(reg_exe())
                .args(["delete", &key, "/f"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    println!(
        "{}",
        if register {
            "Voce di menu registrata per questo utente."
        } else {
            "Voce di menu rimossa."
        }
    );
    Ok(())
}

fn mask(s: &str) -> String {
    let n = s.chars().count();
    let head: String = s.chars().take(2).collect();
    format!(
        "{head}{} ({n} caratteri)",
        "*".repeat(n.saturating_sub(2).min(8))
    )
}

/// Con `windows_subsystem = "windows"` non c'è console: da terminale ci si
/// aggancia a quella di chi ci ha avviato, così la modalità testuale scrive.
fn attach_parent_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        // SAFETY: chiamata Win32 senza puntatori; se non c'è una console
        // genitore fallisce e non succede nulla.
        unsafe {
            AttachConsole(u32::MAX); // ATTACH_PARENT_PROCESS
        }
    }
}

fn run_gui(files: Vec<PathBuf>) -> ExitCode {
    let guard = anonimizza::single_instance::acquire(&files);
    if matches!(guard, anonimizza::single_instance::InstanceGuard::Secondary) {
        return ExitCode::SUCCESS;
    }
    match anonimizza::gui::run(files) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Errore: la finestra non si è avviata ({e}). Riprova; se il problema resta, aggiorna i driver video.");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return run_gui(Vec::new());
    }
    attach_parent_console();
    let settings = anonimizza::settings::load();
    let mut names = settings.names();
    let mut kinds = settings.kinds();
    let (mut files, mut only_list, mut ocr) = (Vec::new(), false, true);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                usage();
                return ExitCode::SUCCESS;
            }
            "--register-context-menu" | "--unregister-context-menu" => {
                return match set_context_menu(args[i].starts_with("--register")) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("Errore: {e}");
                        ExitCode::from(2)
                    }
                };
            }
            "--nome" => {
                i += 1;
                match args.get(i) {
                    Some(n) => names.push(n.clone()),
                    None => {
                        eprintln!("Errore: manca il nome dopo --nome");
                        return ExitCode::from(2);
                    }
                }
            }
            "--importi" => kinds.push(Kind::Importo),
            "--no-ocr" => ocr = false,
            "--solo-elenco" => only_list = true,
            a if a.starts_with('-') => {
                eprintln!("Errore: opzione sconosciuta {a} (usa --help)");
                return ExitCode::from(2);
            }
            f => files.push(PathBuf::from(f)),
        }
        i += 1;
    }
    use std::io::IsTerminal;
    let forced = std::env::var("ANONIMIZZA_CLI")
        .map(|v| v == "1")
        .unwrap_or(false);
    if !forced && !std::io::stdout().is_terminal() {
        return run_gui(files);
    }
    if !names.is_empty() && !kinds.contains(&Kind::Nome) {
        kinds.push(Kind::Nome);
    }
    kinds.sort_by_key(|k| *k as u8);
    kinds.dedup();
    let opts = Options {
        kinds,
        names,
        use_ocr: ocr,
    };
    let cancel = AtomicBool::new(false);
    let mut failed = false;
    for f in &files {
        println!("{}", f.display());
        let rep = match logica::scan(f, &opts, &cancel, &mut |_| {}) {
            Ok(r) => r,
            Err(e) => {
                println!("  ERRORE: {e:#}");
                failed = true;
                continue;
            }
        };
        for fd in &rep.findings {
            println!(
                "  pag. {:>3}  {:<14} {}",
                fd.page,
                anonimizza::i18n::t(fd.kind.key()),
                mask(&fd.text)
            );
        }
        for w in &rep.warnings {
            println!("  AVVISO: {}", anonimizza::i18n::tf(&w.key, &[&w.arg]));
        }
        if only_list || rep.findings.is_empty() {
            continue;
        }
        match logica::apply(f, &rep, &opts, &cancel, &mut |_| {}) {
            Ok(r) => {
                let _ =
                    anonimizza::journal::record("anonimizzazione", std::slice::from_ref(&r.output));
                println!(
                    "  -> {} ({} oscuramenti, verificata)",
                    r.output.display(),
                    r.redacted
                );
            }
            Err(e) => {
                println!("  ERRORE: {e:#}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}
