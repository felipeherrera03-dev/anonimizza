//! Prestazioni: PDF da 200 pagine. Si lancia a mano:
//! `cargo test --release --test perf -- --ignored --nocapture`

use anonimizza::logica::{self, rilevamento::Kind, Options};
use anonimizza::testdata_gen as td;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[repr(C)]
struct Pmc {
    cb: u32,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
    others: [usize; 6],
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn K32GetProcessMemoryInfo(p: *mut std::ffi::c_void, c: *mut Pmc, cb: u32) -> i32;
}

fn peak_mb() -> f64 {
    #[cfg(windows)]
    {
        let mut c = Pmc {
            cb: std::mem::size_of::<Pmc>() as u32,
            page_faults: 0,
            peak_working_set: 0,
            working_set: 0,
            others: [0; 6],
        };
        // SAFETY: struttura con layout PROCESS_MEMORY_COUNTERS e `cb` corretto; handle pseudo del processo.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        if ok != 0 {
            return c.peak_working_set as f64 / 1048576.0;
        }
    }
    0.0
}

#[test]
#[ignore]
fn pdf_200_pagine() {
    let d = std::env::temp_dir().join(format!("anon_perf_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("grande.pdf");
    std::fs::write(&p, td::pdf_molte_pagine(200)).unwrap();
    let size = std::fs::metadata(&p).unwrap().len() as f64 / 1048576.0;
    let o = Options {
        kinds: Kind::ALL.to_vec(),
        names: vec![],
        use_ocr: false,
    };
    let cancel = AtomicBool::new(false);
    let t0 = Instant::now();
    let rep = logica::scan(&p, &o, &cancel, &mut |_| {}).unwrap();
    let t_scan = t0.elapsed();
    let t1 = Instant::now();
    let res = logica::apply(&p, &rep, &o, &cancel, &mut |_| {}).unwrap();
    println!(
        "PDF 200 pagine ({size:.2} MB): analisi {:.2} s, {} trovati; copia+verifica {:.2} s",
        t_scan.as_secs_f64(),
        rep.findings.len(),
        t1.elapsed().as_secs_f64()
    );
    println!(
        "RAM di picco del processo: {:.0} MB (limite 300 MB); output {}",
        peak_mb(),
        res.output.display()
    );
    assert!(peak_mb() < 300.0 || peak_mb() == 0.0, "RAM oltre il limite");
    let _ = std::fs::remove_dir_all(&d);
}
