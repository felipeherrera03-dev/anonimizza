# Anonimizza

Copre i dati personali in un documento prima che tu lo mandi a qualcuno. Lavora sul tuo PC, senza internet, e crea una copia: l'originale resta com'è.

![Anonimizza](docs/screenshot.png)

## Scaricare

[Scarica l'ultima versione](https://github.com/felipeherrera03-dev/anonimizza/releases/latest), per Windows 10 e 11. Windows può mostrare «PC protetto» perché il programma non è ancora firmato: premi **Ulteriori informazioni**, poi **Esegui comunque**.

## Cosa copre

Codice fiscale, partita IVA, IBAN, email, telefoni, indirizzi, targhe, importi e i nomi che scrivi tu. Legge PDF, Word (DOCX), foto e scansioni (PNG, JPG).

## Come si usa

1. Apri il programma e trascina il file nella finestra.
2. Se vuoi coprire dei nomi, scrivili nel riquadro, uno per riga. Il programma non li indovina.
3. Controlla l'elenco di quello che ha trovato e togli la spunta a ciò che deve restare.
4. Premi **Crea copie anonimizzate**.
5. Apri la copia (finisce con `_anonimizzato`) e controllala prima di mandarla.

**Annulla ultima operazione** cancella le copie appena create.

Guida passo passo: [docs/TUTORIAL.md](docs/TUTORIAL.md).

## English

Blacks out personal data (Italian tax code, VAT number, IBAN, email, phone, address, number plate, amounts, names you type) in PDF, DOCX and images. Offline, Windows 10/11. It writes a new copy and never changes the original. Open the copy and check it before sharing.

## Per chi sviluppa

```powershell
cargo build --release
cargo test
```

Licenza [MIT](LICENSE).
