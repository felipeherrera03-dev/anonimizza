//! Falsi positivi e negativi del rilevamento su testi italiani realistici (dati inventati).

use anonimizza::logica::rilevamento::{Detector, Kind};

fn kinds(t: &str) -> Vec<(Kind, String)> {
    let d = Detector::new(&Kind::ALL, &[]).unwrap();
    d.find(t)
        .iter()
        .map(|m| (m.kind, t[m.start..m.end].to_string()))
        .collect()
}

#[test]
fn trova_i_dati_nei_formati_comuni() {
    // (testo, tipo atteso, parte attesa del trovato)
    let si = [
        (
            "C.F.: RSSMRA85T10A562S",
            Kind::CodiceFiscale,
            "RSSMRA85T10A562S",
        ),
        (
            "cod. fisc. rssmra85t10a562s",
            Kind::CodiceFiscale,
            "rssmra85t10a562s",
        ),
        ("P.IVA 12345678903", Kind::PartitaIva, "12345678903"),
        (
            "Partita IVA: IT 12345678903",
            Kind::PartitaIva,
            "IT 12345678903",
        ),
        (
            "IBAN: it60 x054 2811 1010 0000 0123 456",
            Kind::Iban,
            "0123 456",
        ),
        (
            "Bonifico su IT60X0542811101000000123456 entro",
            Kind::Iban,
            "IT60X0542811101000000123456",
        ),
        ("Tel. +39 333 1234567", Kind::Telefono, "+39 333 1234567"),
        ("cell 333.1234567", Kind::Telefono, "333.1234567"),
        ("tel 02 1234567", Kind::Telefono, "02 1234567"),
        ("tel. 0212345678", Kind::Telefono, "0212345678"),
        ("Tel (02) 1234567", Kind::Telefono, "(02) 1234567"),
        ("tel 06/12345678", Kind::Telefono, "06/12345678"),
        ("0039 333 1234567", Kind::Telefono, "0039 333 1234567"),
        ("+39 02 12345678", Kind::Telefono, "+39 02 12345678"),
        ("Targa AB 123 CD", Kind::Targa, "AB 123 CD"),
        ("Via Roma, 12", Kind::Indirizzo, "Via Roma, 12"),
        (
            "Viale dei Mille, 5/B",
            Kind::Indirizzo,
            "Viale dei Mille, 5/B",
        ),
        (
            "Corso Vittorio Emanuele II, 100",
            Kind::Indirizzo,
            "Corso Vittorio Emanuele II, 100",
        ),
        (
            "via Giuseppe Mazzini n. 7",
            Kind::Indirizzo,
            "via Giuseppe Mazzini n. 7",
        ),
        (
            "Via dell'Industria 18 - 20100 Milano (MI)",
            Kind::Indirizzo,
            "20100 Milano (MI)",
        ),
        ("PEC mario@pec.it.", Kind::Email, "mario@pec.it"),
    ];
    for (t, k, part) in si {
        let f = kinds(t);
        assert!(
            f.iter().any(|(kk, s)| *kk == k && s.contains(part)),
            "mancato: {t:?} -> {f:?}"
        );
    }
}

#[test]
fn non_scambia_per_dati_personali_testi_comuni() {
    for t in [
        "Fattura n. 2024/001 del 15/03/2024",
        "data 15-03-2024",
        "Art. 1341 c.c.",
        "ATECO 43.21.01",
        "CAP 20121",
        "D.Lgs. 231/2001",
        "pag. 12 di 30",
        "REA MI-1234567",
        "Ordine n. 20240315001",
        "Codice 12345678901",
        "ID 33312345678901",
        "Rif. 12.345.678",
        "tel 2024 2025 2026",
        "Anno 2024 - 2025 - 2026 - 2027",
        "la via 5 è chiusa",
        "Viale 10",
        "Piazza Affari",
        // checksum errati: non sono codici validi
        "CF RSSMRA85T10A562X",
        "piva 12345678904",
        "IBAN IT60X0542811101000000123457",
    ] {
        assert!(
            kinds(t)
                .iter()
                .all(|(k, _)| *k != Kind::Importo || t.contains('€')),
            "falso positivo: {t:?} -> {:?}",
            kinds(t)
        );
        let f = kinds(t);
        assert!(f.is_empty(), "falso positivo: {t:?} -> {f:?}");
    }
}

/// Limiti noti, documentati: questi falsi positivi si tolgono dall'elenco a mano.
#[test]
fn falsi_positivi_noti_restano_visibili_nell_elenco() {
    assert!(!kinds("Protocollo 0123456789").is_empty());
    assert!(!kinds("Corso di formazione 2024").is_empty());
}

/// Con "Importi" attivo si oscura ogni numero con due decimali, anche senza €:
/// nei preventivi i totali sono scritti "Totale 1.250,00".
#[test]
fn importi_senza_simbolo_euro_sono_trovati() {
    assert!(kinds("Totale 1.250,00")
        .iter()
        .any(|(k, _)| *k == Kind::Importo));
}
