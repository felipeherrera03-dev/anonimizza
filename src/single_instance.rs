//! Istanza singola: mutex con nome + named pipe.
//!
//! 30 file aperti dal menu di Esplora risorse = UNA finestra con tutti i
//! file: la seconda istanza inoltra i percorsi alla prima tramite la pipe
//! `\\.\pipe\Anonimizza-<utente>` e termina.
//! Protezioni: nome legato all'utente, prima istanza esclusiva
//! (`FILE_FLAG_FIRST_PIPE_INSTANCE`, contro chi occupa il nome prima di
//! noi), client remoti rifiutati, messaggio limitato a 1 MB, accettati solo
//! percorsi di file esistenti. Il DACL predefinito della pipe non concede la
//! scrittura ad altri utenti. Solo wrapper Win32 (`unsafe` commentato).

use std::path::PathBuf;

pub const MAX_MESSAGE: u64 = 1024 * 1024;

pub fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    format!(r"\\.\pipe\Anonimizza-{user}")
}

/// Elenco di percorsi separati da `\0` → solo file esistenti.
pub fn parse_paths(data: &[u8]) -> Vec<PathBuf> {
    data.split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| PathBuf::from(String::from_utf8_lossy(s).into_owned()))
        .filter(|p| p.is_file())
        .collect()
}

pub enum InstanceGuard {
    Primary(usize),
    Secondary,
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::io::{FromRawHandle, OwnedHandle};

    pub type Hh = *mut std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateMutexW(
            attrs: *mut std::ffi::c_void,
            initial_owner: i32,
            name: *const u16,
        ) -> Hh;
        pub fn CloseHandle(h: Hh) -> i32;
        pub fn GetLastError() -> u32;
        fn SetLastError(code: u32);
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buffer_size: u32,
            in_buffer_size: u32,
            default_timeout: u32,
            security_attrs: *mut std::ffi::c_void,
        ) -> Hh;
        fn ConnectNamedPipe(pipe: Hh, overlapped: *mut std::ffi::c_void) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            attrs: *mut std::ffi::c_void,
            creation: u32,
            flags: u32,
            template: Hh,
        ) -> Hh;
    }

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const INVALID: isize = -1;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn acquire(files: &[PathBuf]) -> InstanceGuard {
        let name = wide("Local\\AnonimizzaSingleInstance");
        // SAFETY: azzera l'errore del thread: CreateMutexW non lo azzera in caso di successo.
        unsafe { SetLastError(0) };
        // SAFETY: puntatore a stringa UTF-16 terminata da zero, valido per la chiamata.
        let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if h.is_null() {
            return InstanceGuard::Primary(0);
        }
        // SAFETY: GetLastError subito dopo CreateMutexW sullo stesso thread.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            forward(files);
            // SAFETY: `h` è l'handle appena ottenuto e non più usato.
            unsafe { CloseHandle(h) };
            return InstanceGuard::Secondary;
        }
        InstanceGuard::Primary(h as usize)
    }

    pub fn release(h: usize) {
        if h != 0 {
            // SAFETY: handle del mutex creato da `acquire`, chiuso una sola volta (Drop).
            unsafe { CloseHandle(h as Hh) };
        }
    }

    fn forward(files: &[PathBuf]) {
        if files.is_empty() {
            return;
        }
        let name = wide(&pipe_name());
        let mut handle: Hh = std::ptr::null_mut();
        for _ in 0..60 {
            // SAFETY: nome valido; GENERIC_WRITE, OPEN_EXISTING, nessun template.
            let h = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    0x4000_0000,
                    0,
                    std::ptr::null_mut(),
                    3,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if !h.is_null() && h as isize != INVALID {
                handle = h;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if handle.is_null() {
            return;
        }
        let mut payload = Vec::new();
        for f in files {
            payload.extend_from_slice(f.to_string_lossy().as_bytes());
            payload.push(0);
        }
        // SAFETY: handle valido appena creato, ne assumiamo la proprietà (chiuso al drop).
        let mut file = std::fs::File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
        let _ = file.write_all(&payload);
        let _ = file.flush();
    }

    pub fn spawn(tx: std::sync::mpsc::Sender<PathBuf>) {
        std::thread::spawn(move || {
            let name = wide(&pipe_name());
            let mut first = true;
            loop {
                // FILE_FLAG_FIRST_PIPE_INSTANCE (0x80000) solo alla prima creazione:
                // se il nome è già occupato da altri non serviamo nulla.
                let open_mode = 1u32 | if first { 0x0008_0000 } else { 0 };
                // PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS (0x8)
                // SAFETY: parametri validi, nome terminato da zero, nessun SECURITY_ATTRIBUTES.
                let pipe = unsafe {
                    CreateNamedPipeW(
                        name.as_ptr(),
                        open_mode,
                        0x8,
                        1,
                        0,
                        65536,
                        0,
                        std::ptr::null_mut(),
                    )
                };
                if pipe.is_null() || pipe as isize == INVALID {
                    if first {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    continue;
                }
                first = false;
                // SAFETY: `pipe` valido; chiamata bloccante senza OVERLAPPED.
                let ok = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
                // SAFETY: GetLastError subito dopo ConnectNamedPipe.
                if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                    // SAFETY: handle della pipe, non più usato.
                    unsafe { CloseHandle(pipe) };
                    continue;
                }
                // SAFETY: ne assumiamo la proprietà; il drop chiude la pipe.
                let file = std::fs::File::from(unsafe { OwnedHandle::from_raw_handle(pipe) });
                let mut data = Vec::new();
                let _ = file.take(MAX_MESSAGE).read_to_end(&mut data);
                for p in parse_paths(&data) {
                    if tx.send(p).is_err() {
                        return;
                    }
                }
            }
        });
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let InstanceGuard::Primary(h) = self {
            win::release(*h);
            *h = 0;
        }
    }
}

/// Diventa istanza primaria, oppure inoltra `files` alla prima e restituisce `Secondary`.
pub fn acquire(files: &[PathBuf]) -> InstanceGuard {
    #[cfg(windows)]
    {
        win::acquire(files)
    }
    #[cfg(not(windows))]
    {
        let _ = files;
        InstanceGuard::Primary(0)
    }
}

/// Thread server della pipe: vive quanto il processo (finestra chiusa = programma terminato).
pub fn spawn_pipe_server(tx: std::sync::mpsc::Sender<PathBuf>) {
    #[cfg(windows)]
    win::spawn(tx);
    #[cfg(not(windows))]
    let _ = tx;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_only_existing_files() {
        let f = std::env::temp_dir().join(format!("anon_si_{}.txt", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        let mut data = f.to_string_lossy().as_bytes().to_vec();
        data.push(0);
        data.extend_from_slice(b"C:\\non\\esiste.pdf\0");
        assert_eq!(parse_paths(&data), vec![f.clone()]);
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn pipe_name_has_user() {
        assert!(pipe_name().starts_with(r"\\.\pipe\Anonimizza-"));
    }
}
