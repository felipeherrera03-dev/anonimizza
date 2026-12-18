# Anonimizza: STATO

Ultimo aggiornamento: 2026-12-15.

## Cosa fa (ipotesi di scopo, da confermare)

Ipotesi: oscurare dati personali e riservati (codice fiscale, partita IVA, IBAN, email, telefoni,
indirizzi, targhe, importi se richiesto, nomi indicati dall'utente) in PDF, DOCX, PNG e JPG,
producendo una COPIA `nome_anonimizzato.ext` accanto all'originale (poi ` (2)`, ` (3)`). Mai rete,
niente `ai.rs`, niente `ureq` (verifica: `cargo tree | grep -i -E "ureq|reqwest|hyper|rustls|tokio"` non
stampa nulla).

- Rilevamento locale (`logica/rilevamento.rs`): regex + checksum (CF con omocodia, P.IVA, IBAN mod-97).
  Importi spenti di default. Nomi: dall'elenco dell'utente, senza distinzione di maiuscole, anche in ordine inverso.
- Elenco dei trovati con testo intorno, casella per ogni voce, anteprima con riquadri per le immagini.
- Lavoro in thread separato, annullabile (Esc), avanzamento per file. Un file alla volta, pagina per pagina.
- Dopo il salvataggio la copia viene RILETTA e verificata (vedi sotto); se un dato oscurato e' ancora
  recuperabile la copia viene cancellata e si segnala l'errore.
- OCR di sistema `Windows.Media.Ocr` (crate `windows`, nessun download): italiano se installato, altrimenti
  lingua del profilo, altrimenti inglese. Usato per immagini, scansioni PDF e immagini nei DOCX.
- Journal (`%APPDATA%\Anonimizza\journal.jsonl`): solo percorsi delle copie create; "Annulla ultima
  operazione" le elimina. Nessun log di contenuto.
- Istanza singola (mutex + named pipe), menu contestuale HKCU (`--register-context-menu`), "Invia a" via installer.

## Oscuramento reale

- PDF: interprete del content stream (`docengine/pdf_text.rs`, `fonts.rs`): testo con coordinate, ToUnicode,
  Widths/W, Form XObject. I glifi trovati vengono TOLTI dalle stringhe (Tj/TJ/'/") e sostituiti da una
  compensazione TJ che mantiene la posizione del resto; sopra viene disegnato un riquadro nero.
  Rimossi `/ActualText`, `/Alt`, Info, XMP, Annots, AcroForm, Names (JS, allegati), Outlines, StructTreeRoot,
  Thumb, PieceInfo; poi `prune_objects` e salvataggio completo (niente aggiornamenti incrementali).
  Scansioni: OCR dell'immagine della pagina, pixel annerito, ricodifica JPEG (anche con strato di testo invisibile).
- DOCX: testo sostituito nei run (paragrafo intero, valori spezzati tra run), revisioni accettate (`w:del`
  eliminato, `w:ins` spacchettato), commenti, people, customXml, miniature, custom.xml, printerSettings, glossary
  eliminati con relazioni e content-types; core.xml e app.xml svuotati; `docVars`, `attachedTemplate`,
  `dataBinding` rimossi; `descr/title/name` degli oggetti puliti; target `mailto:` con dati sostituiti.
  Immagini in `word/media`: OCR e annerimento, le altre ripulite da EXIF/chunk di testo. Timestamp ZIP azzerati.
- Immagini: pixel annerito, ricodifica (EXIF/XMP/GPS spariti), orientamento EXIF applicato.

## Verifica nel prodotto (dopo il salvataggio)

PDF: testo riestratto per pagina, ricerca nel file grezzo e in ogni stream decompresso (testo, UTF-16BE, esadecimale),
stringhe degli oggetti, pixel dei riquadri delle immagini. DOCX: nessuna parte accessoria, nessun `delText`/commento,
testo dei paragrafi e byte di ogni voce. Immagini: pixel scuri nei riquadri + nuova OCR. I valori esclusi
dall'utente (stesso testo anche altrove) non entrano nel controllo.

## Stile (Apple/Figma, stesso del riferimento Confronta)

- Codice: `src/gui/palette.rs` (palette chiaro/scuro, `style()`, `card()`, `pill()`, `primary()`), uso in `src/gui/mod.rs`.
- Pannelli grigio #F5F5F7 / #1C1C1E con margine 16; schede bianche / #2C2C2E con angoli 14 e bordo sottile.
- File = schede arrotondate (angolo 12), selezionata con bordo blu; stato come capsula colorata con testo (non solo colore).
- Pulsante primario "Crea copie anonimizzate": capsula (angolo 16), blu #0071E3. Unico accento: blu. Niente gradienti, niente emoji, font Segoe UI.
- Elenco dati trovati in scheda bianca arrotondata, tipo di dato come capsula blu; testo da oscurare evidenziato arancione, escluso = barrato.
- Icona finestra: blu invece di verde acqua. Comportamento, scorciatoie (Ctrl+O, Ctrl+Invio, Esc) e testi invariati.
- Screenshot: solo con prova fuori schermo (copia temporanea fuori dal repo, finestra a x=-3000, senza taskbar).

## Deviazioni dallo stack (motivate)

- Niente pdfium: la DLL non e' disponibile offline qui e non si puo' scaricare; il PDF e' letto con lopdf
  (come Comprimi). Conseguenza: nessun rendering delle pagine PDF, quindi niente OCR di pagine "disegnate"
  con vettori e nessuna anteprima grafica di pagina PDF (l'elenco mostra il testo con il contesto).
  Le scansioni con una sola immagine per pagina (JPEG o Flate RGB/grigio 8 bit) sono coperte.
- `quick-xml` per il DOCX (come da stack), `regex` per il rilevamento, `ab_glyph` SOLO con la feature `testdata`
  (generatore dei file di prova, non entra nell'exe).
- Nome della pipe con il nome utente e non con il SID (evita chiamate Win32 aggiuntive); la pipe e' protetta da
  `FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS` e dal DACL predefinito (scrittura non concessa ad altri utenti).
- Nessun `src/log.rs`: il programma non scrive log di contenuto. Testi di errore della logica in italiano nel codice.
- Renderer eframe predefinito (glow). Il ripiego wgpu/WARP NON e' stato aggiunto ne' provato (nessun PC senza GPU a disposizione).

## Revisione e sicurezza (fatta da me, skill codice-sicuro / revisione-codice / pentest)

Trovato e corretto:
1. `CreateMutexW` non azzera l'ultimo errore: aggiunta `SetLastError(0)` prima (rischio: istanza scambiata per seconda).
2. Named pipe: dal modello di Comprimi mancavano prima istanza esclusiva, rifiuto dei client remoti, limite di 1 MB,
   solo file esistenti, attesa con tentativi. Aggiunti.
3. Contenuto di pagina PDF letto con limite di decompressione (`get_page_content_with_limit`); stream limitati a 32 MB.
4. `/ActualText` e `/Alt` nei BDC (testo nascosto) rimossi; Info, XMP, annotazioni, campi modulo, JS, allegati, miniature.
5. `attachedTemplate` nelle relazioni DOCX (percorso con il nome utente) eliminato.
6. Output: nome riservato con `create_new`, scrittura su `.parte` e rinomina, cancellazione di parziali su errore o annullo;
   nomi puliti da caratteri bidi/riservati; percorso <= 240 caratteri.
7. Impostazioni e journal scritti con `.tmp` + `sync_all` + rinomina; i nomi si salvano solo con "Ricorda i nomi".

Provato con test: zip slip, DTD/XXE, bomba ZIP (300 MB), file vuoto/finto, estensione sbagliata, originale mai modificato,
secondo run senza sovrascrivere, annullo senza file parziali, esclusione di un trovato rispettata.
Il rilevamento OCR corregge solo le confusioni tipiche (0/O, 1/I, 5/S) nei CF e solo se il checksum torna valido.

## Limiti noti (da conoscere prima di usarlo su dati veri)

- PDF con font senza mappa Unicode (Type0 senza ToUnicode, Type3 senza ToUnicode): oltre il 10% di glifi non decifrabili
  su una pagina il file e' BLOCCATO (nessuna copia). Sotto soglia, i pochi glifi non decifrabili non sono verificabili.
- TrueType simbolici senza ToUnicode e senza codifica sono letti come WinAnsi: se il PDF usa codici privati il testo
  non e' riconosciuto e non viene oscurato (non rilevabile dal programma).
- Immagini PDF non JPEG/Flate 8 bit (CCITT, JBIG2, indicizzate, 1 bit): avviso, non analizzate. Immagini inline (BI) non analizzate.
- Form XObject condivisi tra pagine: il testo oscurato nel form vale per tutte le pagine che lo usano.
- PDF protetti da password: rifiutati con messaggio (non si chiede ne' si salva la password).
- Pagine con vettori o testo convertito in tracciati: non rilevabile senza rendering.
- DOCX: grafici, oggetti OLE incorporati e campi senza testo nei `w:t` non analizzati (avviso). Maschera fissa `██████`
  (U+2588: Word usa un font di ripiego se manca). Dati spezzati da una nuova riga di paragrafo non sono uniti.
- Telefoni/targhe/indirizzi sono euristici: possibili falsi positivi (si escludono nell'elenco) e mancati (indirizzi su piu' righe).
- Le immagini senza OCR (lingua mancante) non vengono analizzate: nessun trovato non vuol dire nessun dato.
- Nessuna selezione manuale di aree sull'immagine.

## Misure (questo PC, non il PC di riferimento)

- Eseguibile release: 9.039.872 byte (8,62 MiB; installer atteso < 10 MB dopo lzma2).
- Avvio a freddo fino alla finestra: 0,34 s (SSD). RAM a finestra aperta: 88 MB.
- PDF 200 pagine sintetico (2000 trovati): analisi 0,27 s, copia + verifica 0,60 s, picco RAM 23 MB.
- Su HDD/i3-5005U/4 GB: NON misurato.

## Test

`cargo test`: 20 unitari (checksum CF/P.IVA/IBAN con valore valido e alterato, CMap, immagini, EXIF, settings,
journal, pipe, i18n it/en con le stesse chiavi) + 9 integrazione (PDF, pagina CID, riquadri neri, esclusioni,
annullo, DOCX, DOCX ostili, file finti, immagini e scansioni con OCR). `tests/perf.rs` e' `#[ignore]`.
I dati di prova sono generati da `testdata_gen` (nessun documento reale); i test con OCR si saltano se l'OCR manca.
Il valore atteso dei test e' scritto a mano nei dati di partenza, non copiato dall'output.

## NON verificato

- Interfaccia grafica: avvio, resa e istanza singola con piu' file provati solo brevemente (avvio in 0,34 s);
  la prova di inoltro tra due istanze NON ha dato un esito attendibile e NON e' stata ripetuta (lavoro interrotto
  su richiesta). Da provare a mano. Tema scuro, DPI 150-200%, Desktop remoto, PC senza GPU: non provati.
- Apertura delle copie DOCX in Word e dei PDF in Acrobat/Edge (la validita' e' verificata solo con lopdf, zip e rilettura propria).
- Installer: `ISCC.exe` non presente, `installer\anonimizza.iss` NON compilato. L'exe va copiato in `eseguibile\`.
- Menu contestuale e disinstallazione dal registro: non eseguiti.
- Git: nessun add/commit (richiesta esplicita).

## Come provarlo a mano

1. `cargo run --features testdata --bin genera_testdata` poi aprire `testdata\anonimizza\*`.
2. Finestra: trascina `pdf_fattura.pdf`, controlla l'elenco, "Crea copie anonimizzate", apri la copia e prova a selezionare/copiare il testo.
3. Terminale: `anonimizza file.pdf --nome "Mario Rossi" --solo-elenco`.

## Revisione indipendente (2026-12-15)

Revisore diverso dall'autore, metodo delle skill revisione-codice, codice-sicuro e pentest. Nessuna finestra
aperta, nessun `git`. Prove in `tests/revisione.rs` e `tests/rilevamento_it.rs` (dati tutti inventati).

### Trovato e corretto (con test)

- ALTA, crash: la seconda analisi dopo la fine di un thread di lavoro dava ACCESS_VIOLATION (OCR WinRT: l'MTA veniva
  smontato quando l'ultimo thread terminava, le fabbriche in cache restavano a memoria morta). Riprodotto con un test;
  corretto con un thread che tiene vivo l'MTA (`docengine/ocr.rs`). Test: `ocr_sopravvive_alla_fine_dei_thread_di_lavoro`.
- ALTA, privacy: `/ActualText` e `/Alt` nei dizionari annidati (es. `/Resources/Properties`) non venivano tolti: la copia
  veniva rifiutata dalla verifica (nessuna perdita, ma il file non era anonimizzabile). Ora tolti ovunque (`pdf::sanitize`).
- ALTA, privacy: dati in attributi DOCX (alias/tag dei controlli, nomi di segnalibro, ecc.) restavano; ora mascherati se
  il rilevatore li trova. `<![CDATA[...]]>` dentro `w:t` sfuggiva all'oscuramento: ora trattato come testo.
- MEDIA, privacy: PNG/JPEG non ricodificati (immagini in `word/media`) conservavano dati dopo IEND/EOI e chunk
  privati/iCCP: ora lista bianca dei chunk PNG, taglio dopo IEND e dopo EOI.
- MEDIA: la verifica DOCX non guardava i NOMI delle parti dello zip: ora una parte con un dato oscurato nel nome blocca la copia.
- MEDIA, DoS: ToUnicode con migliaia di `bfrange` (memoria illimitata), pagine PDF con milioni di glifi o Form XObject
  che si ripetono (memoria): aggiunti limiti (300.000 voci, 4 milioni di glifi, 64 MB di form per pagina).
- MEDIA, sicurezza: "Annulla ultima operazione" cancellava qualunque file elencato nel journal; ora solo file con
  `_anonimizzato` nel nome. `--register-context-menu` usava `reg` dal percorso di ricerca: ora `%SystemRoot%\System32\reg.exe`.
- BASSA: file `.doc`/DOCX cifrato (contenitore OLE) ora ha un messaggio chiaro; nome `.parte` costruito senza passare da
  `display()` (nomi non UTF-8); telefoni `(02) 1234567`, `06/12345678`, `0039 333 ...` e CAP dopo trattino ora trovati.
- Binario pubblicato: `eseguibile\anonimizza.exe` conteneva 438 volte il percorso `C:\Users\<utente>\.cargo\...`
  (messaggi di panic). Ricompilato con `--remap-path-prefix` (vedi README).

### Provato e a posto (eseguito)

PDF: nessun dato in Info, XMP, annotazioni, moduli, segnalibri, JavaScript, allegati, miniature, oggetti orfani, revisioni
incrementali precedenti; PDF cifrato, troncato, pagina 20000x20000, stream bomba, albero pagine circolare. DOCX: dato su
piu' run, `w:ins`/`w:del`, note a piè di pagina e finali, intestazioni, campi, SDT, caselle di testo, core/app/custom,
miniature, customXml, glossary, commenti, zip con voci duplicate, XML profondo, entita' non definite. Immagini: pixel
realmente neri, EXIF/GPS/XMP/tEXt assenti, dimensioni 100000x100000 rifiutate. Nomi con accenti e spazi, collisioni
`(2)`/`(3)`, file gia' anonimizzato, file aperto in esclusiva da un altro programma (errore chiaro, nessun output),
CLI mascherata. Rilevamento: nessun tempo esplosivo su input ostili (regex Rust a tempo lineare), 20.000 nomi senza panic.
Impostazioni: nomi salvati solo con "Ricorda i nomi" e rimossi se disattivato. Journal: solo percorsi.
Dipendenze: `cargo tree` senza ureq/reqwest/hyper/rustls/tokio/openssl/native-tls; licenze (da `cargo metadata`, 233 crate)
tutte permissive; da conoscere: BSL-1.0, CC0, Unicode-3.0, un crate con `MIT OR Apache-2.0 OR LGPL` (si usa MIT) e i font di egui
(OFL-1.1 / Ubuntu Font Licence): citarli in un file NOTICE alla pubblicazione.

### Aperto (serve una decisione o una prova su Windows)

- CF con checksum errato (refuso o OCR sbagliato) NON viene oscurato: scelta di progetto, ma un refuso su un dato
  reale resta in chiaro. Valutare "oscura ogni sequenza con forma di CF".
- Falsi positivi noti: `Protocollo 0123456789` come telefono, `Corso di formazione 2024` come indirizzo. Si tolgono a mano.
  Numeri verdi (800...) non rilevati.
- Verifica solo sui valori trovati: nomi in forme non scritte nell'elenco (es. `Mario_Rossi` in un attributo) non si vedono.
- Testo in Pattern/Type3/SMask e Form oltre profondita' 6 del PDF non viene letto (non oscurato ne' verificato).
- Zip: `MAX_XML` 64 MB e `MAX_TOTAL` 400 MB possono usare gigabyte di RAM su un PC da 4 GB (un file ostile puo' fermare il programma, non altro).
- Pipe/mutex: chi gira come lo stesso utente puo' occupare il nome (il programma in quel caso non inoltra i file); percorsi UNC
  accettati dalla pipe (richiesta SMB verso un server qualsiasi: solo con codice locale gia' in esecuzione).
- Ricerca DLL: nessun `SetDefaultDllDirectories`; non aggiunto perche' non provabile qui (rischio di rompere OpenGL).
- Variabili `ANONIMIZZA_CLI`, `ANONIMIZZA_APPDATA`, `ANONIMIZZA_LANG` attive anche nella build installata (non cambiano
  la sicurezza ma contraddicono "solo in sviluppo"); servono ai test.
- Il journal cresce senza limite e contiene percorsi completi (anche nomi di file con nomi di persone), solo in `%APPDATA%`.
- Copia `.parte` e file vuoto riservato restano se il processo viene ucciso a meta'.

### NON verificato

Avvio e uso della finestra, istanza singola con piu' file, Word/Acrobat che aprono le copie, `cargo audit`/`cargo deny`
(non installati), installer (`ISCC` assente), menu contestuale reale, disinstallazione, HDD/PC di riferimento,
OCR su documenti reali (solo sintetici), password reale su PDF (prova solo con dizionario /Encrypt finto).
