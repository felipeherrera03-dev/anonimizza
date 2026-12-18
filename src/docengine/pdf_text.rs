//! Interprete minimo del content stream PDF: testo con coordinate, righe,
//! immagini e riscrittura che RIMUOVE i glifi (non si limita a coprirli).

use super::fonts::{font_id, num, FontInfo, MAX_STREAM};
use anyhow::{bail, Result};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct Glyph {
    pub text: String,
    /// [x0, y0, x1, y1] nello spazio pagina (punti).
    pub bbox: [f64; 4],
    pub stream: usize,
    pub op: usize,
    pub elem: usize,
    pub start: usize,
    pub len: usize,
    /// Avanzamento in millesimi di em (unità del numero in un array TJ).
    pub adv: f64,
    pub size: f64,
    pub mapped: bool,
}

#[derive(Debug, Clone)]
pub struct StreamOps {
    pub id: Option<ObjectId>,
    pub ops: Vec<Operation>,
}

#[derive(Debug, Clone)]
pub struct ImageRef {
    pub id: ObjectId,
    pub bbox: [f64; 4],
}

#[derive(Debug, Default)]
pub struct PageScan {
    pub glyphs: Vec<Glyph>,
    pub streams: Vec<StreamOps>,
    pub images: Vec<ImageRef>,
    pub unmapped: usize,
    pub unbalanced_q: usize,
    pub page_box: [f64; 4],
}

pub struct Line {
    pub text: String,
    pub byte_of_char: Vec<usize>,
    pub glyph_of_char: Vec<Option<usize>>,
}

impl Line {
    /// Indici dei glifi che coprono l'intervallo di byte `[b0, b1)`.
    pub fn glyphs_in(&self, b0: usize, b1: usize) -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for (i, b) in self.byte_of_char.iter().enumerate() {
            if *b >= b0 && *b < b1 {
                if let Some(g) = self.glyph_of_char[i] {
                    if v.last() != Some(&g) {
                        v.push(g);
                    }
                }
            }
        }
        v
    }
}

type M = [f64; 6];
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn apply(m: &M, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

#[derive(Clone)]
struct State {
    ctm: M,
    font: Option<Rc<FontInfo>>,
    fs: f64,
    tc: f64,
    tw: f64,
    th: f64,
    tl: f64,
    rise: f64,
    tm: M,
    tlm: M,
}

struct Ctx<'a> {
    doc: &'a Document,
    out: PageScan,
    fonts: HashMap<String, Rc<FontInfo>>,
    forms_seen: usize,
    form_bytes: usize,
    overflow: bool,
}

/// Limite di glifi per pagina: un contenuto ostile non deve esaurire la memoria.
const MAX_GLYPHS: usize = 4_000_000;

fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

/// Cerca `name` nella categoria (`Font`, `XObject`) del primo dizionario che la contiene.
fn res_get<'a>(
    doc: &'a Document,
    res: &[&'a Dictionary],
    cat: &[u8],
    name: &[u8],
) -> Option<(Option<ObjectId>, &'a Object)> {
    for r in res {
        let Ok(c) = r.get(cat) else { continue };
        let Ok(cd) = deref(doc, c).as_dict() else {
            continue;
        };
        if let Ok(o) = cd.get(name) {
            return Some((font_id(o), deref(doc, o)));
        }
    }
    None
}

fn nums(ops: &[Object]) -> Vec<f64> {
    ops.iter().filter_map(num).collect()
}

pub fn page_resources(doc: &Document, page: ObjectId) -> Vec<&Dictionary> {
    let mut v = Vec::new();
    if let Ok((d, ids)) = doc.get_page_resources(page) {
        if let Some(d) = d {
            v.push(d);
        }
        for id in ids {
            if let Ok(d) = doc.get_dictionary(id) {
                v.push(d);
            }
        }
    }
    v
}

fn page_box(doc: &Document, page: ObjectId) -> [f64; 4] {
    let mut cur = Some(page);
    let mut guard = 0;
    while let Some(id) = cur {
        guard += 1;
        if guard > 32 {
            break;
        }
        let Ok(d) = doc.get_dictionary(id) else { break };
        if let Ok(a) = d.get(b"MediaBox").map(|o| deref(doc, o)) {
            if let Ok(arr) = a.as_array() {
                let v: Vec<f64> = arr.iter().filter_map(|o| num(deref(doc, o))).collect();
                if v.len() == 4 {
                    return [
                        v[0].min(v[2]),
                        v[1].min(v[3]),
                        v[0].max(v[2]),
                        v[1].max(v[3]),
                    ];
                }
            }
        }
        cur = d.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    [0.0, 0.0, 612.0, 792.0]
}

/// Analizza una pagina: glifi (con riquadri), immagini e operazioni da riscrivere.
pub fn scan_page(doc: &Document, page: ObjectId) -> Result<PageScan> {
    let bytes = doc
        .get_page_content_with_limit(page, 2 * MAX_STREAM)
        .map_err(|_| anyhow::anyhow!("contenuto di pagina troppo grande o illeggibile"))?;
    if bytes.len() > 2 * MAX_STREAM {
        bail!("contenuto di pagina troppo grande");
    }
    let content =
        Content::decode(&bytes).map_err(|_| anyhow::anyhow!("contenuto pagina illeggibile"))?;
    let mut ctx = Ctx {
        doc,
        out: PageScan {
            page_box: page_box(doc, page),
            ..Default::default()
        },
        fonts: HashMap::new(),
        forms_seen: 0,
        form_bytes: 0,
        overflow: false,
    };
    ctx.out.streams.push(StreamOps {
        id: None,
        ops: content.operations,
    });
    let res = page_resources(doc, page);
    let mut st = State {
        ctm: ID,
        font: None,
        fs: 0.0,
        tc: 0.0,
        tw: 0.0,
        th: 1.0,
        tl: 0.0,
        rise: 0.0,
        tm: ID,
        tlm: ID,
    };
    let depth = run(&mut ctx, 0, &res, &mut st, 0);
    ctx.out.unbalanced_q = depth;
    if ctx.overflow {
        bail!("pagina con troppo contenuto: rifiutata per sicurezza");
    }
    Ok(ctx.out)
}

/// Esegue uno stream; ritorna la profondità `q` non chiusa.
fn run<'a>(
    ctx: &mut Ctx<'a>,
    sidx: usize,
    res: &[&'a Dictionary],
    st: &mut State,
    depth: usize,
) -> usize {
    let ops = std::mem::take(&mut ctx.out.streams[sidx].ops);
    let mut stack: Vec<State> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        let o = &op.operands;
        match op.operator.as_str() {
            "q" => stack.push(st.clone()),
            "Q" => {
                if let Some(s) = stack.pop() {
                    *st = s;
                }
            }
            "cm" => {
                let n = nums(o);
                if n.len() == 6 {
                    st.ctm = mul(&[n[0], n[1], n[2], n[3], n[4], n[5]], &st.ctm);
                }
            }
            "BT" => {
                st.tm = ID;
                st.tlm = ID;
            }
            "Tf" => {
                if let (Some(Object::Name(n)), Some(sz)) = (o.first(), o.get(1).and_then(num)) {
                    st.fs = sz;
                    st.font = load_font(ctx, sidx, res, n);
                }
            }
            "Tc" => st.tc = o.first().and_then(num).unwrap_or(0.0),
            "Tw" => st.tw = o.first().and_then(num).unwrap_or(0.0),
            "Tz" => st.th = o.first().and_then(num).unwrap_or(100.0) / 100.0,
            "TL" => st.tl = o.first().and_then(num).unwrap_or(0.0),
            "Ts" => st.rise = o.first().and_then(num).unwrap_or(0.0),
            "Td" | "TD" => {
                let n = nums(o);
                if n.len() == 2 {
                    if op.operator == "TD" {
                        st.tl = -n[1];
                    }
                    st.tlm = mul(&[1.0, 0.0, 0.0, 1.0, n[0], n[1]], &st.tlm);
                    st.tm = st.tlm;
                }
            }
            "Tm" => {
                let n = nums(o);
                if n.len() == 6 {
                    st.tlm = [n[0], n[1], n[2], n[3], n[4], n[5]];
                    st.tm = st.tlm;
                }
            }
            "T*" => next_line(st),
            "Tj" => {
                if let Some(Object::String(b, _)) = o.first() {
                    show(ctx, st, sidx, i, 0, b);
                }
            }
            "'" => {
                next_line(st);
                if let Some(Object::String(b, _)) = o.first() {
                    show(ctx, st, sidx, i, 0, b);
                }
            }
            "\"" => {
                st.tw = o.first().and_then(num).unwrap_or(st.tw);
                st.tc = o.get(1).and_then(num).unwrap_or(st.tc);
                next_line(st);
                if let Some(Object::String(b, _)) = o.get(2) {
                    show(ctx, st, sidx, i, 2, b);
                }
            }
            "TJ" => {
                if let Some(Object::Array(items)) = o.first() {
                    for (k, it) in items.iter().enumerate() {
                        match it {
                            Object::String(b, _) => show(ctx, st, sidx, i, k, b),
                            other => {
                                if let Some(n) = num(other) {
                                    let tx = -n / 1000.0 * st.fs * st.th;
                                    st.tm = mul(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &st.tm);
                                }
                            }
                        }
                    }
                }
            }
            "Do" => {
                if let Some(Object::Name(n)) = o.first() {
                    do_xobject(ctx, res, st, n, depth);
                }
            }
            _ => {}
        }
    }
    ctx.out.streams[sidx].ops = ops;
    stack.len()
}

fn next_line(st: &mut State) {
    st.tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], &st.tlm);
    st.tm = st.tlm;
}

fn load_font<'a>(
    ctx: &mut Ctx<'a>,
    sidx: usize,
    res: &[&'a Dictionary],
    name: &[u8],
) -> Option<Rc<FontInfo>> {
    let (id, obj) = res_get(ctx.doc, res, b"Font", name)?;
    let key = match id {
        Some(i) => format!("{i:?}"),
        None => format!("s{sidx}:{}", String::from_utf8_lossy(name)),
    };
    if let Some(f) = ctx.fonts.get(&key) {
        return Some(f.clone());
    }
    let d = obj.as_dict().ok()?;
    let f = Rc::new(FontInfo::load(ctx.doc, d));
    ctx.fonts.insert(key, f.clone());
    Some(f)
}

fn show(ctx: &mut Ctx<'_>, st: &mut State, sidx: usize, op: usize, elem: usize, bytes: &[u8]) {
    let Some(font) = st.font.clone() else { return };
    if ctx.out.glyphs.len() >= MAX_GLYPHS {
        ctx.overflow = true;
        return;
    }
    let mut pos = 0;
    while pos < bytes.len() {
        let take = if font.two_byte && pos + 1 < bytes.len() {
            2
        } else {
            1
        };
        let code = bytes[pos..pos + take]
            .iter()
            .fold(0u32, |a, b| (a << 8) | *b as u32);
        let w = font.width(code);
        let is_space = take == 1 && code == 32;
        let extra = st.tc + if is_space { st.tw } else { 0.0 };
        let adv_tj = if st.fs.abs() > 1e-9 {
            w + extra * 1000.0 / st.fs
        } else {
            0.0
        };
        let wx = w / 1000.0 * st.fs * st.th;
        let m = mul(&st.tm, &st.ctm);
        let y0 = st.rise + font.descent * st.fs;
        let y1 = st.rise + font.ascent * st.fs;
        let corners = [
            apply(&m, 0.0, y0),
            apply(&m, wx, y0),
            apply(&m, 0.0, y1),
            apply(&m, wx, y1),
        ];
        let (mut x0, mut y0b, mut x1, mut y1b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in corners {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0b = y0b.min(y);
            y1b = y1b.max(y);
        }
        let uni = font.unicode(code);
        let mapped = uni.is_some();
        if !mapped {
            ctx.out.unmapped += 1;
        }
        let eff_size = (st.fs * (m[0].hypot(m[1]))).abs();
        ctx.out.glyphs.push(Glyph {
            text: uni.unwrap_or_else(|| "\u{FFFD}".to_string()),
            bbox: [x0, y0b, x1, y1b],
            stream: sidx,
            op,
            elem,
            start: pos,
            len: take,
            adv: adv_tj,
            size: eff_size,
            mapped,
        });
        let tx = (w / 1000.0 * st.fs + extra) * st.th;
        st.tm = mul(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &st.tm);
        pos += take;
    }
}

fn do_xobject<'a>(
    ctx: &mut Ctx<'a>,
    res: &[&'a Dictionary],
    st: &mut State,
    name: &[u8],
    depth: usize,
) {
    let Some((id, obj)) = res_get(ctx.doc, res, b"XObject", name) else {
        return;
    };
    let Object::Stream(s) = obj else { return };
    let subtype = s
        .dict
        .get(b"Subtype")
        .ok()
        .and_then(|o| o.as_name().ok())
        .unwrap_or(b"");
    if subtype == b"Image" {
        if let Some(id) = id {
            let c = [
                apply(&st.ctm, 0.0, 0.0),
                apply(&st.ctm, 1.0, 0.0),
                apply(&st.ctm, 0.0, 1.0),
                apply(&st.ctm, 1.0, 1.0),
            ];
            let xs = c.iter().map(|p| p.0);
            let ys = c.iter().map(|p| p.1);
            ctx.out.images.push(ImageRef {
                id,
                bbox: [
                    xs.clone().fold(f64::MAX, f64::min),
                    ys.clone().fold(f64::MAX, f64::min),
                    xs.fold(f64::MIN, f64::max),
                    ys.fold(f64::MIN, f64::max),
                ],
            });
        }
    } else if subtype == b"Form" && depth < 6 && ctx.forms_seen < 2000 {
        ctx.forms_seen += 1;
        let Ok(bytes) = s.decompressed_content_with_limit(MAX_STREAM) else {
            return;
        };
        ctx.form_bytes += bytes.len();
        if ctx.form_bytes > 2 * MAX_STREAM {
            ctx.overflow = true;
            return;
        }
        let Ok(content) = Content::decode(&bytes) else {
            return;
        };
        let mut fres: Vec<&Dictionary> = Vec::new();
        if let Ok(r) = s.dict.get(b"Resources") {
            if let Ok(d) = deref(ctx.doc, r).as_dict() {
                fres.push(d);
            }
        }
        fres.extend_from_slice(res);
        let mut inner = st.clone();
        if let Some(Object::Array(a)) = s.dict.get(b"Matrix").ok().map(|o| deref(ctx.doc, o)) {
            let n = nums(a);
            if n.len() == 6 {
                inner.ctm = mul(&[n[0], n[1], n[2], n[3], n[4], n[5]], &st.ctm);
            }
        }
        let idx = ctx.out.streams.len();
        ctx.out.streams.push(StreamOps {
            id,
            ops: content.operations,
        });
        run(ctx, idx, &fres, &mut inner, depth + 1);
    }
}

impl PageScan {
    /// Righe di testo ricostruite dall'ordine dei glifi e dalla geometria.
    pub fn lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut cur: Option<Line> = None;
        let mut prev: Option<&Glyph> = None;
        let mut ypos = 0.0;
        for (gi, g) in self.glyphs.iter().enumerate() {
            let cy = (g.bbox[1] + g.bbox[3]) / 2.0;
            let size = g.size.max(1.0);
            let mut new_line = cur.is_none();
            let mut gap_space = false;
            if let Some(p) = prev {
                let tol = 0.5 * size.max(p.size);
                if (cy - ypos).abs() > tol || g.bbox[0] < p.bbox[2] - 3.0 * size {
                    new_line = true;
                } else if g.bbox[0] - p.bbox[2] > 0.2 * size {
                    gap_space = true;
                }
            }
            if new_line {
                if let Some(l) = cur.take() {
                    lines.push(l);
                }
                cur = Some(Line {
                    text: String::new(),
                    byte_of_char: Vec::new(),
                    glyph_of_char: Vec::new(),
                });
            }
            ypos = cy;
            let Some(l) = cur.as_mut() else { continue };
            if gap_space && !g.text.starts_with(' ') && !l.text.ends_with(' ') && !l.text.is_empty()
            {
                l.byte_of_char.push(l.text.len());
                l.glyph_of_char.push(None);
                l.text.push(' ');
            }
            for ch in g.text.chars() {
                l.byte_of_char.push(l.text.len());
                l.glyph_of_char.push(Some(gi));
                l.text.push(ch);
            }
            prev = Some(g);
        }
        if let Some(l) = cur {
            lines.push(l);
        }
        lines
    }

    /// Testo completo della pagina (righe separate da a capo).
    pub fn text(&self) -> String {
        self.lines()
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn visible_chars(&self) -> usize {
        self.glyphs
            .iter()
            .filter(|g| g.mapped && !g.text.trim().is_empty())
            .count()
    }
}

fn real(v: f64) -> Object {
    Object::Real(v)
}

fn push_str(items: &mut Vec<Object>, bytes: &[u8], fmt: &StringFormat) {
    if !bytes.is_empty() {
        items.push(Object::String(bytes.to_vec(), *fmt));
    }
}

fn push_num(items: &mut Vec<Object>, n: f64) {
    if let Some(Object::Real(last)) = items.last_mut() {
        *last += n;
    } else if let Some(Object::Integer(last)) = items.last().cloned() {
        items.pop();
        items.push(real(last as f64 + n));
    } else {
        items.push(real(n));
    }
}

/// Riscrive una stringa togliendo i byte dei glifi rimossi; compensa
/// l'avanzamento con un numero TJ così il resto della riga non si sposta.
fn rewrite_string(items: &mut Vec<Object>, bytes: &[u8], fmt: &StringFormat, removed: &[&Glyph]) {
    let mut cursor = 0;
    let mut sorted: Vec<&&Glyph> = removed.iter().collect();
    sorted.sort_by_key(|g| g.start);
    for g in sorted {
        if g.start < cursor {
            continue;
        }
        push_str(items, &bytes[cursor..g.start], fmt);
        push_num(items, -g.adv);
        cursor = g.start + g.len;
    }
    push_str(items, &bytes[cursor.min(bytes.len())..], fmt);
}

const HIDDEN_KEYS: [&[u8]; 4] = [b"ActualText", b"Alt", b"E", b"TU"];

fn strip_marked_content(op: &mut Operation) {
    if op.operator == "BDC" || op.operator == "DP" {
        for o in op.operands.iter_mut() {
            if let Object::Dictionary(d) = o {
                for k in HIDDEN_KEYS {
                    d.remove(k);
                }
            }
        }
    }
}

/// Nuove operazioni per ogni stream che contiene glifi da rimuovere
/// (e per tutti gli stream: pulizia di `ActualText`/`Alt` nei BDC).
pub fn redact_ops(scan: &PageScan, remove: &HashSet<usize>) -> Vec<(usize, Vec<Operation>)> {
    let mut by_op: HashMap<(usize, usize), Vec<&Glyph>> = HashMap::new();
    for gi in remove {
        if let Some(g) = scan.glyphs.get(*gi) {
            by_op.entry((g.stream, g.op)).or_default().push(g);
        }
    }
    let mut out = Vec::new();
    for (si, s) in scan.streams.iter().enumerate() {
        let touched = by_op.keys().any(|(a, _)| *a == si);
        let mut new_ops: Vec<Operation> = Vec::with_capacity(s.ops.len());
        let mut changed = touched;
        for (i, op) in s.ops.iter().enumerate() {
            let mut op = op.clone();
            if matches!(op.operator.as_str(), "BDC" | "DP") {
                let before = op.operands.len();
                strip_marked_content(&mut op);
                changed |= before > 0;
            }
            let Some(rem) = by_op.get(&(si, i)) else {
                new_ops.push(op);
                continue;
            };
            let mut items: Vec<Object> = Vec::new();
            let mut pre: Vec<Operation> = Vec::new();
            match op.operator.as_str() {
                "Tj" | "'" | "\"" => {
                    let k = if op.operator == "\"" { 2 } else { 0 };
                    if op.operator == "\"" {
                        pre.push(Operation::new("Tw", vec![op.operands[0].clone()]));
                        pre.push(Operation::new("Tc", vec![op.operands[1].clone()]));
                    }
                    if op.operator != "Tj" {
                        pre.push(Operation::new("T*", vec![]));
                    }
                    if let Some(Object::String(b, f)) = op.operands.get(k) {
                        let r: Vec<&Glyph> = rem.to_vec();
                        rewrite_string(&mut items, b, f, &r);
                    }
                }
                _ => {
                    // TJ
                    if let Some(Object::Array(arr)) = op.operands.first() {
                        for (k, it) in arr.iter().enumerate() {
                            match it {
                                Object::String(b, f) => {
                                    let r: Vec<&Glyph> =
                                        rem.iter().copied().filter(|g| g.elem == k).collect();
                                    rewrite_string(&mut items, b, f, &r);
                                }
                                other => match num(other) {
                                    Some(n) => push_num(&mut items, n),
                                    None => items.push(other.clone()),
                                },
                            }
                        }
                    }
                }
            }
            new_ops.extend(pre);
            new_ops.push(Operation::new("TJ", vec![Object::Array(items)]));
        }
        if si == 0 {
            changed = true;
        }
        if changed {
            out.push((si, new_ops));
        }
    }
    out
}

/// Riquadro neri da disegnare in coda al contenuto della pagina.
pub fn black_boxes(rects: &[[f64; 4]], unbalanced_q: usize) -> Vec<Operation> {
    let mut v = Vec::new();
    for _ in 0..unbalanced_q {
        v.push(Operation::new("Q", vec![]));
    }
    v.push(Operation::new("q", vec![]));
    v.push(Operation::new("rg", vec![real(0.0), real(0.0), real(0.0)]));
    for r in rects {
        v.push(Operation::new(
            "re",
            vec![real(r[0]), real(r[1]), real(r[2] - r[0]), real(r[3] - r[1])],
        ));
        v.push(Operation::new("f", vec![]));
    }
    v.push(Operation::new("Q", vec![]));
    v
}

pub fn encode_ops(ops: Vec<Operation>) -> Result<Vec<u8>> {
    Content { operations: ops }
        .encode()
        .map_err(|_| anyhow::anyhow!("scrittura del contenuto di pagina non riuscita"))
}
