//! DOCX: pacchetto ZIP con limiti anti-bomba, XML senza DTD, riscrittura del
//! testo nei run, accettazione delle revisioni, pulizia di commenti,
//! miniature, proprietà e parti accessorie.

use crate::logica::rilevamento::Detector;
use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;

pub const MAX_ENTRIES: usize = 5000;
pub const MAX_TOTAL: u64 = 400 * 1024 * 1024;
pub const MAX_ENTRY: u64 = 200 * 1024 * 1024;
pub const MAX_RATIO: u64 = 200;
pub const MAX_XML: usize = 64 * 1024 * 1024;
pub const MAX_DEPTH: usize = 256;
pub const MASK: &str = "██████";

pub struct Package {
    pub entries: Vec<(String, Vec<u8>)>,
}

impl Package {
    pub fn read(path: &Path) -> Result<Package> {
        let file =
            std::fs::File::open(path).with_context(|| format!("apertura {}", path.display()))?;
        let mut zip = zip::ZipArchive::new(file)
            .map_err(|_| anyhow::anyhow!("il file non è un DOCX valido"))?;
        if zip.len() > MAX_ENTRIES {
            bail!(
                "il DOCX contiene troppe parti ({}): rifiutato per sicurezza",
                zip.len()
            );
        }
        let mut total = 0u64;
        let mut entries = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip
                .by_index(i)
                .map_err(|_| anyhow::anyhow!("DOCX danneggiato"))?;
            if f.is_dir() {
                continue;
            }
            let name = f.name()?.into_owned();
            if f.enclosed_name().is_none() || name.contains('\\') || name.starts_with('/') {
                bail!("il DOCX contiene un percorso non sicuro ({name}): rifiutato");
            }
            let declared = f.size();
            let comp = f.compressed_size().max(1);
            if declared > MAX_ENTRY || (declared > 1024 * 1024 && declared / comp > MAX_RATIO) {
                bail!("il DOCX sembra una bomba di compressione: rifiutato");
            }
            let mut buf = Vec::with_capacity(declared.min(8 * 1024 * 1024) as usize);
            (&mut f).take(MAX_ENTRY + 1).read_to_end(&mut buf)?;
            total += buf.len() as u64;
            if buf.len() as u64 > MAX_ENTRY || total > MAX_TOTAL {
                bail!("il DOCX è troppo grande da elaborare in sicurezza");
            }
            entries.push((name, buf));
        }
        if !entries.iter().any(|(n, _)| n == "[Content_Types].xml")
            || !entries.iter().any(|(n, _)| n == "word/document.xml")
        {
            bail!("il file non è un documento Word (DOCX) valido");
        }
        Ok(Package { entries })
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b.as_slice())
    }

    pub fn set(&mut self, name: &str, data: Vec<u8>) {
        if let Some(e) = self.entries.iter_mut().find(|(n, _)| n == name) {
            e.1 = data;
        }
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let file = std::fs::File::create(path)?;
        let mut w = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        // [Content_Types].xml per primo, come richiesto da OPC.
        let mut order: Vec<&(String, Vec<u8>)> = self.entries.iter().collect();
        order.sort_by_key(|(n, _)| n != "[Content_Types].xml");
        for (name, data) in order {
            w.start_file(name.as_str(), opt)?;
            w.write_all(data)?;
        }
        let mut inner = w.finish()?;
        inner.flush()?;
        inner.get_ref().sync_all()?;
        Ok(())
    }
}

fn local(name: &[u8]) -> &[u8] {
    match name.iter().position(|b| *b == b':') {
        Some(p) => &name[p + 1..],
        None => name,
    }
}

/// Parti XML con testo da analizzare.
pub fn is_text_part(name: &str) -> bool {
    let n = name.to_lowercase();
    if !n.starts_with("word/") || !n.ends_with(".xml") || n.contains("/_rels/") {
        return false;
    }
    let base = n.rsplit('/').next().unwrap_or("");
    !matches!(
        base,
        "styles.xml"
            | "settings.xml"
            | "fonttable.xml"
            | "websettings.xml"
            | "numbering.xml"
            | "stylewitheffects.xml"
            | "stylesWithEffects.xml"
    ) && !n.starts_with("word/theme/")
        && !is_dropped(name)
}

/// Parti eliminate dalla copia anonimizzata.
pub fn is_dropped(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("customxml/")
        || n.starts_with("docprops/thumbnail")
        || n == "docprops/custom.xml"
        || n.starts_with("word/comments")
        || n == "word/people.xml"
        || n.starts_with("word/glossary/")
        || n.starts_with("word/printersettings/")
}

/// Valore di un riferimento XML (`&amp;`, `&#233;`): da quick-xml 0.38 arriva come evento a parte.
fn entita(r: &quick_xml::events::BytesRef) -> Option<char> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c);
    }
    match r.decode().ok()?.as_ref() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

pub fn parse_xml(bytes: &[u8]) -> Result<Vec<Event<'static>>> {
    if bytes.len() > MAX_XML {
        bail!("parte XML troppo grande");
    }
    let mut r = Reader::from_reader(bytes);
    let mut out = Vec::new();
    let mut depth = 0usize;
    // Testo, CDATA e riferimenti (&amp;) si ricompongono in un solo evento: spezzato
    // in più pezzi un dato personale sfuggirebbe all'oscuramento.
    let mut testo = String::new();
    loop {
        let ev = r
            .read_event()
            .map_err(|_| anyhow::anyhow!("XML non valido nel documento"))?;
        match &ev {
            Event::Text(t) => {
                testo.push_str(
                    &t.decode()
                        .map_err(|_| anyhow::anyhow!("XML non valido nel documento"))?,
                );
                continue;
            }
            Event::CData(c) => {
                testo.push_str(&String::from_utf8_lossy(c));
                continue;
            }
            Event::GeneralRef(g) => {
                testo.push(
                    entita(g).ok_or_else(|| anyhow::anyhow!("XML con entità non supportate"))?,
                );
                continue;
            }
            _ => {}
        }
        if !testo.is_empty() {
            out.push(Event::Text(BytesText::new(&testo).into_owned()));
            testo.clear();
        }
        match &ev {
            Event::Eof => break,
            Event::DocType(_) => {
                bail!("il documento contiene una DTD XML: rifiutato per sicurezza")
            }
            Event::Start(_) => {
                depth += 1;
                if depth > MAX_DEPTH {
                    bail!("XML troppo annidato: rifiutato");
                }
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        out.push(ev.into_owned());
    }
    Ok(out)
}

pub fn write_xml(events: &[Event<'static>]) -> Result<Vec<u8>> {
    let mut w = Writer::new(Vec::new());
    for e in events {
        w.write_event(e.clone())?;
    }
    Ok(w.into_inner())
}

const REMOVE: &[&str] = &[
    "del",
    "moveFrom",
    "rPrChange",
    "pPrChange",
    "sectPrChange",
    "tblPrChange",
    "trPrChange",
    "tcPrChange",
    "tblGridChange",
    "numberingChange",
    "cellDel",
    "cellIns",
    "cellMerge",
    "commentRangeStart",
    "commentRangeEnd",
    "commentReference",
    "dataBinding",
    "docVars",
    "attachedTemplate",
    "rsids",
    "delText",
    "delInstrText",
    "moveFromRangeStart",
    "moveFromRangeEnd",
    "moveToRangeStart",
    "moveToRangeEnd",
];
const UNWRAP: &[&str] = &["ins", "moveTo"];
const TEXT_EL: &[&str] = &["t", "instrText", "delText"];
const CLEAR_ATTR: &[&str] = &["descr", "title", "tooltip", "instr", "alt", "name"];

fn is_in(list: &[&str], name: &[u8]) -> bool {
    let l = local(name);
    list.iter().any(|x| x.as_bytes() == l)
}

/// Accetta le revisioni, toglie commenti e altri residui nascosti.
fn prepare(events: Vec<Event<'static>>, det: Option<&Detector>) -> Vec<Event<'static>> {
    let mut out = Vec::with_capacity(events.len());
    let mut skip_depth = 0usize;
    for ev in events {
        if skip_depth > 0 {
            match &ev {
                Event::Start(_) => skip_depth += 1,
                Event::End(_) => skip_depth -= 1,
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Start(s) => {
                if is_in(REMOVE, s.name().as_ref()) {
                    skip_depth = 1;
                } else if !is_in(UNWRAP, s.name().as_ref()) {
                    out.push(Event::Start(clean_attrs(s, det)));
                }
            }
            Event::Empty(s) => {
                if !is_in(REMOVE, s.name().as_ref()) && !is_in(UNWRAP, s.name().as_ref()) {
                    out.push(Event::Empty(clean_attrs(s, det)));
                }
            }
            Event::End(e) => {
                if !is_in(UNWRAP, e.name().as_ref()) {
                    out.push(Event::End(e));
                }
            }
            Event::Comment(_) => {}
            other => out.push(other),
        }
    }
    out
}

/// Valori di attributo con un dato personale (alias/tag dei campi, nomi di segnalibro...):
/// la parte trovata diventa la maschera. Solo valori con lettere: i numeri strutturali restano.
fn mask_matches(det: &Detector, val: &str) -> Option<String> {
    if val.len() < 4 || !val.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    let ms = det.find(val);
    if ms.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut pos = 0;
    for m in ms {
        out.push_str(&val[pos..m.start]);
        out.push_str(MASK);
        pos = m.end;
    }
    out.push_str(&val[pos..]);
    Some(out)
}

fn clean_attrs(s: BytesStart<'static>, det: Option<&Detector>) -> BytesStart<'static> {
    let lname = local(s.name().as_ref()).to_vec();
    let is_doc_obj = lname == b"docPr" || lname == b"cNvPr";
    let mut changed = false;
    let mut attrs: Vec<(String, String)> = Vec::new();
    for a in s.attributes().flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let lk = key.rsplit(':').next().unwrap_or("").to_string();
        let val = a
            .unescape_value()
            .map(|v| v.to_string())
            .unwrap_or_default();
        let clear = if lk == "name" {
            is_doc_obj
        } else {
            CLEAR_ATTR.contains(&lk.as_str())
                && (is_doc_obj
                    || lk == "tooltip"
                    || lk == "instr"
                    || det.is_some_and(|d| !d.find(&val).is_empty()))
        };
        if clear && !val.is_empty() {
            changed = true;
            attrs.push((
                key,
                if lk == "name" {
                    "Oggetto".to_string()
                } else {
                    String::new()
                },
            ));
        } else if let Some(masked) = det.and_then(|d| mask_matches(d, &val)) {
            changed = true;
            attrs.push((key, masked));
        } else {
            attrs.push((key, val));
        }
    }
    if !changed {
        return s;
    }
    let name = String::from_utf8_lossy(s.name().as_ref()).to_string();
    let mut n = BytesStart::new(name);
    for (k, v) in &attrs {
        n.push_attribute((k.as_str(), v.as_str()));
    }
    n
}

#[derive(Debug, Clone, Copy)]
enum Seg {
    Text(usize),
    Sep,
}

struct Para {
    segs: Vec<Seg>,
}

fn paragraphs(events: &[Event<'static>]) -> Result<(Vec<Para>, Vec<String>)> {
    let mut paras: Vec<Para> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut in_t = 0usize;
    let mut texts = vec![String::new(); events.len()];
    for (i, e) in events.iter().enumerate() {
        match e {
            Event::Start(s) => {
                let l = local(s.name().as_ref()).to_vec();
                if l == b"p" {
                    paras.push(Para { segs: Vec::new() });
                    stack.push(paras.len() - 1);
                } else if is_in(TEXT_EL, &l) {
                    in_t += 1;
                }
            }
            Event::End(s) => {
                let l = local(s.name().as_ref()).to_vec();
                if l == b"p" {
                    stack.pop();
                } else if is_in(TEXT_EL, &l) {
                    in_t = in_t.saturating_sub(1);
                }
            }
            Event::Empty(s) => {
                let qn = s.name();
                let l = local(qn.as_ref());
                if matches!(l, b"tab" | b"br" | b"cr") {
                    if let Some(p) = stack.last() {
                        paras[*p].segs.push(Seg::Sep);
                    }
                }
            }
            Event::Text(t) if in_t > 0 => {
                texts[i] = t
                    .decode()
                    .ok()
                    .and_then(|d| quick_xml::escape::unescape(&d).ok().map(|u| u.into_owned()))
                    .ok_or_else(|| anyhow::anyhow!("XML con entità non supportate"))?;
                match stack.last() {
                    Some(p) => paras[*p].segs.push(Seg::Text(i)),
                    None => paras.push(Para {
                        segs: vec![Seg::Text(i)],
                    }),
                }
            }
            _ => {}
        }
    }
    Ok((paras, texts))
}

fn para_text(p: &Para, texts: &[String]) -> String {
    let mut s = String::new();
    for g in &p.segs {
        match g {
            Seg::Text(i) => s.push_str(&texts[*i]),
            Seg::Sep => s.push(' '),
        }
    }
    s
}

#[derive(Debug, Clone)]
pub struct RawFinding {
    pub para: usize,
    pub c0: usize,
    pub c1: usize,
    pub kind: crate::logica::rilevamento::Kind,
    pub text: String,
    pub before: String,
    pub after: String,
}

fn char_range(s: &str, b0: usize, b1: usize) -> (usize, usize) {
    (s[..b0].chars().count(), s[..b1].chars().count())
}

fn take_chars(s: &str, from: usize, n: usize) -> String {
    s.chars().skip(from).take(n).collect()
}

pub fn scan_part(bytes: &[u8], det: &Detector) -> Result<Vec<RawFinding>> {
    let events = prepare(parse_xml(bytes)?, Some(det));
    let (paras, texts) = paragraphs(&events)?;
    let mut out = Vec::new();
    for (pi, p) in paras.iter().enumerate() {
        let s = para_text(p, &texts);
        if s.is_empty() {
            continue;
        }
        for m in det.find(&s) {
            let (c0, c1) = char_range(&s, m.start, m.end);
            out.push(RawFinding {
                para: pi,
                c0,
                c1,
                kind: m.kind,
                text: s[m.start..m.end].to_string(),
                before: take_chars(&s, c0.saturating_sub(30), c0 - c0.saturating_sub(30)),
                after: take_chars(&s, c1, 30),
            });
        }
    }
    Ok(out)
}

/// Testo completo (paragrafi separati da a capo) per le verifiche finali.
pub fn part_text(bytes: &[u8]) -> Result<String> {
    let events = prepare(parse_xml(bytes)?, None);
    let (paras, texts) = paragraphs(&events)?;
    Ok(paras
        .iter()
        .map(|p| para_text(p, &texts))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Sostituisce nei run i testi selezionati `(paragrafo, c0, c1)` e rimuove
/// ogni revisione e annotazione. Verifica che il testo corrisponda.
pub fn redact_part(
    bytes: &[u8],
    sel: &[(usize, usize, usize, String)],
    det: &Detector,
) -> Result<Vec<u8>> {
    let mut events = prepare(parse_xml(bytes)?, Some(det));
    let (paras, texts) = paragraphs(&events)?;
    let mut edits: std::collections::HashMap<usize, Vec<(usize, usize, bool)>> = Default::default();
    for (pi, c0, c1, expect) in sel {
        let Some(p) = paras.get(*pi) else {
            bail!("il documento è cambiato dopo l'analisi: rianalizza il file");
        };
        let full = para_text(p, &texts);
        if take_chars(&full, *c0, c1 - c0) != *expect {
            bail!("il documento è cambiato dopo l'analisi: rianalizza il file");
        }
        let mut pos = 0usize;
        let mut first = true;
        for g in &p.segs {
            let (len, ev) = match g {
                Seg::Text(i) => (texts[*i].chars().count(), Some(*i)),
                Seg::Sep => (1, None),
            };
            let (s0, s1) = (pos, pos + len);
            pos = s1;
            let (a, b) = ((*c0).max(s0), (*c1).min(s1));
            if a < b {
                if let Some(i) = ev {
                    edits.entry(i).or_default().push((a - s0, b - s0, first));
                    first = false;
                }
            }
        }
    }
    for (i, mut list) in edits {
        list.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut chars: Vec<char> = texts[i].chars().collect();
        for (a, b, mask) in list {
            let rep: Vec<char> = if mask {
                MASK.chars().collect()
            } else {
                Vec::new()
            };
            chars.splice(a..b, rep);
        }
        let s: String = chars.into_iter().collect();
        events[i] = Event::Text(BytesText::new(&s).into_owned());
    }
    write_xml(&events)
}

/// Elimina parti accessorie, svuota le proprietà, ripulisce relazioni e tipi.
pub fn sanitize_package(pkg: &mut Package, det: &Detector) -> Result<Vec<String>> {
    let mut notes = Vec::new();
    let dropped: HashSet<String> = pkg
        .entries
        .iter()
        .map(|(n, _)| n.clone())
        .filter(|n| is_dropped(n))
        .collect();
    pkg.entries.retain(|(n, _)| !is_dropped(n));
    // .rels delle parti eliminate
    pkg.entries.retain(|(n, _)| {
        if let Some((dir, file)) = n.rsplit_once("/_rels/") {
            let owner = file.trim_end_matches(".rels");
            let owner_path = if dir.is_empty() {
                owner.to_string()
            } else {
                format!("{dir}/{owner}")
            };
            !dropped.contains(&owner_path)
        } else {
            true
        }
    });
    for (name, data) in pkg.entries.iter_mut() {
        let ln = name.to_lowercase();
        if ln == "docprops/core.xml" {
            *data = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"/>"#.to_vec();
        } else if ln == "docprops/app.xml" {
            *data = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"/>"#.to_vec();
        } else if ln.ends_with(".rels") {
            let base_dir = match name.rsplit_once("/_rels/") {
                Some((d, _)) => d.to_string(),
                None => String::new(),
            };
            *data = clean_rels(data, &base_dir, &dropped, det)?;
        } else if ln == "[content_types].xml" {
            *data = clean_content_types(data, &dropped)?;
        } else if ln == "word/settings.xml" {
            let ev = prepare(parse_xml(data)?, None);
            *data = write_xml(&ev)?;
        }
    }
    for (n, _) in &pkg.entries {
        let l = n.to_lowercase();
        if l.starts_with("word/embeddings/") {
            notes.push("oggetti_incorporati".to_string());
            break;
        }
    }
    if pkg
        .entries
        .iter()
        .any(|(n, _)| n.to_lowercase().starts_with("word/charts/"))
    {
        notes.push("grafici".to_string());
    }
    Ok(notes)
}

fn resolve(base_dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_string();
    }
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        vec![]
    } else {
        base_dir.split('/').collect()
    };
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn clean_rels(
    data: &[u8],
    base_dir: &str,
    dropped: &HashSet<String>,
    det: &Detector,
) -> Result<Vec<u8>> {
    let events = parse_xml(data)?;
    let mut out = Vec::new();
    for ev in events {
        if let Event::Empty(s) = &ev {
            if local(s.name().as_ref()) == b"Relationship" {
                let mut target = String::new();
                let mut external = false;
                let mut template = false;
                for a in s.attributes().flatten() {
                    let v = a
                        .unescape_value()
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    match a.key.as_ref() {
                        b"Target" => target = v,
                        b"TargetMode" => external = v == "External",
                        b"Type" => template = v.ends_with("/attachedTemplate"),
                        _ => {}
                    }
                }
                if template || (!external && dropped.contains(&resolve(base_dir, &target))) {
                    continue;
                }
                if external && !det.find(&target).is_empty() {
                    let mut n = BytesStart::new("Relationship");
                    for a in s.attributes().flatten() {
                        let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
                        let v = if k == "Target" {
                            "about:blank".to_string()
                        } else {
                            a.unescape_value()
                                .map(|v| v.to_string())
                                .unwrap_or_default()
                        };
                        n.push_attribute((k.as_str(), v.as_str()));
                    }
                    out.push(Event::Empty(n));
                    continue;
                }
            }
        }
        out.push(ev);
    }
    write_xml(&out)
}

fn clean_content_types(data: &[u8], dropped: &HashSet<String>) -> Result<Vec<u8>> {
    let events = parse_xml(data)?;
    let mut out = Vec::new();
    for ev in events {
        if let Event::Empty(s) = &ev {
            if local(s.name().as_ref()) == b"Override" {
                let part = s
                    .attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == b"PartName")
                    .and_then(|a| a.unescape_value().ok().map(|v| v.to_string()))
                    .unwrap_or_default();
                if dropped.contains(part.trim_start_matches('/')) {
                    continue;
                }
            }
        }
        out.push(ev);
    }
    write_xml(&out)
}

#[cfg(test)]
mod test_entita {
    use super::*;

    #[test]
    fn testo_cdata_ed_entita_diventano_un_solo_pezzo() {
        let ev = parse_xml(b"<a>A &amp; B<![CDATA[ c]]>&#33;</a>").unwrap();
        let testi: Vec<String> = ev
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) => Some(t.decode().unwrap().into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(testi, ["A &amp; B c!"]);
    }
}
