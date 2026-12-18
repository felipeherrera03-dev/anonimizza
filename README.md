# Anonimizza

**English** · [Italiano](#italiano)

Black out personal data in PDF, Word and image files. It runs fully offline, never sends anything over the network, and always writes a **new copy** next to the original (`name_anonimizzato.pdf`). The original is never touched.

![Anonimizza](docs/screenshot.png)

## What it finds

Italian tax code (codice fiscale), VAT number (partita IVA), IBAN, email, phone numbers, addresses, number plates, amounts, and any names you type in. It checks the checksums of tax codes, VAT numbers and IBANs, so random digits are not flagged.

Works on PDF, DOCX, PNG and JPG. Scanned pages and images are read with the built-in Windows OCR.

If Windows shows "Windows protected your PC", it is because the program is not signed yet: choose **More info** and then **Run anyway**, only if you downloaded it from this repository.

## How to use

1. Run `anonimizza.exe` and drop your files on the window.
2. Review the list of findings and untick anything you want to keep.
3. Press **Crea copie anonimizzate**. "Annulla ultima operazione" deletes the copies, unless you edited them since.

Command line: `anonimizza file.pdf --nome "Mario Rossi" --importi` (add `--solo-elenco` to only list findings).

## Please read

Automatic detection is not perfect. **Always open the copy and check it before you share it.** Names are only found if you type them in. Text inside unusual PDF structures may be missed; the program refuses to write the copy when its own check finds leftovers in what it handles.

## Build

Windows 10/11 and Rust stable.

```powershell
cargo build --release
cargo test
```

To keep your user name out of the binary, build with `$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"`.

Design notes and limits: [docs/STATO.md](docs/STATO.md). License: MIT.

---

## Italiano

Oscura i dati personali in PDF, Word e immagini. Funziona del tutto offline, non usa mai la rete e scrive sempre una **copia nuova** accanto all'originale (`nome_anonimizzato.pdf`): l'originale non viene mai toccato.

**Cosa trova:** codice fiscale, partita IVA, IBAN, email, telefoni, indirizzi, targhe, importi e i nomi che scrivi tu. Controlla le cifre di controllo di codice fiscale, partita IVA e IBAN, quindi non segna numeri a caso. Le pagine scansionate e le immagini si leggono con l'OCR di Windows.

**Come si usa:** apri `anonimizza.exe`, trascina i file, togli la spunta a ciò che non va oscurato e premi «Crea copie anonimizzate».

**Attenzione:** il riconoscimento automatico non è perfetto. **Apri sempre la copia e controllala prima di condividerla.** I nomi si trovano solo se li scrivi tu.

Se Windows mostra «PC protetto da Windows», è perché il programma non è ancora firmato: scegli **Ulteriori informazioni** e poi **Esegui comunque**, solo se l'hai scaricato da questo repository.
