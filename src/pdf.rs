//! PDF files: a background thread reads one, renders its pages on request (hayro, a
//! pure-Rust rasterizer), reads its outline (bookmarks) and each page's text with where
//! every character sits. The GUI draws what comes back (see `gui/pdf_view.rs`).
//!
//! hayro's documents and caches aren't `Send`, so each open PDF has its own thread that
//! owns them; it ends when the `PdfDoc` is dropped.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use hayro::hayro_interpret::{self as hi, Device, TransformExt};
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Object, ObjectIdentifier};
use hayro::hayro_syntax::{self as hs, Pdf};

/// The largest side of a rendered page, in pixels (bigger zooms stretch it): textures and
/// memory stay bounded however far in one zooms.
pub const MAX_SIDE: f32 = 4096.0;

/// Whether a file is a PDF: its name ends in `.pdf`, or it starts with `%PDF-`.
pub fn is_pdf(path: &Path) -> bool {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return true;
    }
    use std::io::Read;
    let mut head = [0u8; 5];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok_and(|_| &head == b"%PDF-")
}

/// A page rendered by the background thread: premultiplied RGBA.
pub struct Rendered {
    pub page: usize,
    /// Pixels per PDF point it was rendered at.
    pub scale: f32,
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// An entry of the document's outline (its bookmarks / table of contents).
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    /// How deep in the outline (0 = top level).
    pub depth: usize,
    pub page: usize,
    /// Where on the page it points, in points from the page's top (None = its top).
    pub y: Option<f32>,
}

/// A character on a page, in the order the page's content draws it (reading order in
/// most documents), with its box in points from the page's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfChar {
    pub text: String,
    pub rect: [f32; 4],
}

/// A link on a page: where it's clicked (points from the page's top left) and where it
/// goes.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfLink {
    pub rect: [f32; 4],
    pub target: LinkTarget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// A place in this document: a page, and how far down it in points (None = its top).
    Page(usize, Option<f32>),
    /// A web address (or another URI).
    Uri(String),
}

/// What the document is, once read.
#[derive(Clone, Debug, Default)]
pub struct DocInfo {
    /// Each page's size in points (as shown, rotation applied).
    pub sizes: Vec<(f32, f32)>,
    pub outline: Arc<Vec<OutlineItem>>,
}

enum Reply {
    Loaded(DocInfo),
    Failed(String),
    Page(Rendered),
    Text(usize, Vec<PdfChar>, Vec<PdfLink>),
}

enum Request {
    /// Pages to render (replacing the previous list).
    Render(Vec<(usize, f32)>),
    /// A page's text and links.
    Text(usize),
}

/// The state of one open PDF, as the GUI sees it.
pub enum Load {
    Loading,
    Ready(Arc<DocInfo>),
    Failed(String),
}

pub struct PdfDoc {
    /// The file as read (a change on disk means reading it again).
    pub stamp: Option<crate::fileops::DiskStamp>,
    pub load: Load,
    /// Each page's text, as it arrives (asked for with `want_text`).
    pub text: HashMap<usize, Arc<Vec<PdfChar>>>,
    /// Each page's links (arriving with its text).
    pub links: HashMap<usize, Arc<Vec<PdfLink>>>,
    asked_text: HashSet<usize>,
    req: Sender<Request>,
    replies: Receiver<Reply>,
    /// The last list of wanted pages sent (not sent again while it doesn't change).
    sent: Vec<(usize, f32)>,
}

impl PdfDoc {
    /// Start reading `path` in the background; `wake` is called whenever something
    /// arrives (to redraw the window).
    pub fn open(path: &Path, wake: impl Fn() + Send + 'static) -> PdfDoc {
        let (req, req_rx) = channel::<Request>();
        let (tx, replies) = channel();
        let stamp = crate::fileops::DiskStamp::of(path);
        let p = path.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("pdf".into())
            .spawn(move || worker(&p, req_rx, tx, wake));
        let load = match spawned {
            Ok(_) => Load::Loading,
            Err(e) => Load::Failed(format!("couldn't start a thread: {e}")),
        };
        PdfDoc {
            stamp,
            load,
            text: HashMap::new(),
            links: HashMap::new(),
            asked_text: HashSet::new(),
            req,
            replies,
            sent: Vec::new(),
        }
    }

    /// Pages rendered since the last call (the document's size and outline, and pages'
    /// text, are taken in here too).
    pub fn poll(&mut self) -> Vec<Rendered> {
        let mut out = Vec::new();
        while let Ok(r) = self.replies.try_recv() {
            match r {
                Reply::Loaded(info) => self.load = Load::Ready(Arc::new(info)),
                Reply::Failed(e) => self.load = Load::Failed(e),
                Reply::Page(p) => out.push(p),
                Reply::Text(page, chars, links) => {
                    self.text.insert(page, Arc::new(chars));
                    self.links.insert(page, Arc::new(links));
                }
            }
        }
        out
    }

    /// The pages to render, most wanted first, each at its scale (pixels per point).
    /// Replaces the previous list: pages scrolled away before their turn are skipped.
    pub fn want(&mut self, pages: Vec<(usize, f32)>) {
        if pages != self.sent {
            let _ = self.req.send(Request::Render(pages.clone()));
            self.sent = pages;
        }
    }

    /// Ask for a page's text and links (once; they arrive in `text` and `links`).
    pub fn want_text(&mut self, page: usize) {
        if self.asked_text.insert(page) {
            let _ = self.req.send(Request::Text(page));
        }
    }

    #[cfg(test)]
    pub fn info(&self) -> Option<&Arc<DocInfo>> {
        match &self.load {
            Load::Ready(i) => Some(i),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn sizes(&self) -> Vec<(f32, f32)> {
        self.info().map(|i| i.sizes.clone()).unwrap_or_default()
    }
}

fn worker(
    path: &Path,
    req: Receiver<Request>,
    tx: Sender<Reply>,
    wake: impl Fn() + Send + 'static,
) {
    let send = |r: Reply| {
        let ok = tx.send(r).is_ok();
        wake();
        ok
    };
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            send(Reply::Failed(e.to_string()));
            return;
        }
    };
    let pdf = match Pdf::new(Arc::new(data)) {
        Ok(p) => p,
        Err(e) => {
            send(Reply::Failed(match e {
                hs::LoadPdfError::Decryption(_) => {
                    "it's encrypted (password-protected PDFs aren't supported)".into()
                }
                _ => "it isn't a valid PDF".into(),
            }));
            return;
        }
    };
    let pages = pdf.pages();
    let sizes: Vec<(f32, f32)> = pages.iter().map(|p| p.render_dimensions()).collect();
    if sizes.is_empty() {
        send(Reply::Failed("it has no pages".into()));
        return;
    }
    let xref = pdf.xref();
    let catalog = xref.get::<Dict>(xref.root_id());
    let ids = page_ids(&pdf);
    let outline = Arc::new(
        catalog
            .as_ref()
            .map(|c| read_outline(&pdf, c, &ids))
            .unwrap_or_default(),
    );
    if !send(Reply::Loaded(DocInfo { sizes, outline })) {
        return;
    }
    let cache = hayro::RenderCache::new();
    let text_cache = hi::InterpreterCache::new();
    let settings = hi::InterpreterSettings::default();
    let mut todo: Vec<(usize, f32)> = Vec::new();
    let mut texts: Vec<usize> = Vec::new();
    loop {
        // Wait for work, then take everything asked since.
        if todo.is_empty() && texts.is_empty() {
            match req.recv() {
                Ok(Request::Render(l)) => todo = l,
                Ok(Request::Text(p)) => texts.push(p),
                Err(_) => return,
            }
        }
        loop {
            match req.try_recv() {
                Ok(Request::Render(l)) => todo = l,
                Ok(Request::Text(p)) => texts.push(p),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        // Text first: it's quick, and selecting waits for it.
        if !texts.is_empty() {
            let page = texts.remove(0);
            let chars = pages
                .get(page)
                .map(|pg| page_text(pg, &text_cache, &settings))
                .unwrap_or_default();
            let links = match (pages.get(page), &catalog) {
                (Some(pg), Some(c)) => page_links(pg, c, &ids, &pdf),
                _ => vec![],
            };
            if !send(Reply::Text(page, chars, links)) {
                return;
            }
            continue;
        }
        // Everything wanted is shown already.
        if todo.is_empty() {
            continue;
        }
        let (page, scale) = todo.remove(0);
        let Some(pg) = pages.get(page) else { continue };
        let ps = hayro::PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        };
        let pix = hayro::render(
            pg,
            &cache,
            &settings,
            &hayro::RenderSettings::default(),
            &ps,
        );
        let size = [pix.width() as usize, pix.height() as usize];
        let rgba = pix.data_as_u8_slice().to_vec();
        if !send(Reply::Page(Rendered {
            page,
            scale,
            size,
            rgba,
        })) {
            return;
        }
    }
}

// ============================================================================ text

/// A page's characters: its content is run through a device that keeps only the glyphs
/// (their Unicode text and boxes), invisible ones included (the text layer of scans).
fn page_text<'a>(
    page: &'a hs::page::Page<'a>,
    cache: &hi::InterpreterCache<'a>,
    settings: &hi::InterpreterSettings,
) -> Vec<PdfChar> {
    let (w, h) = page.render_dimensions();
    let transform = page.initial_transform(true).to_kurbo();
    let mut ctx = hi::Context::new(
        transform,
        hi::kurbo::Rect::new(0.0, 0.0, w as f64, h as f64),
        cache,
        page.xref(),
        settings.clone(),
    );
    let mut dev = TextDevice { chars: Vec::new() };
    hi::interpret_page(page, &mut ctx, &mut dev);
    dev.chars
}

struct TextDevice {
    chars: Vec<PdfChar>,
}

impl<'a> Device<'a> for TextDevice {
    fn draw_path(&mut self, _: &hi::kurbo::BezPath, _: hi::DrawProps<'a>, _: &hi::DrawMode) {}
    fn push_clip_path(&mut self, _: &hi::ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<hi::SoftMask<'a>>,
        _: hi::BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(
        &mut self,
        run: &hi::font::GlyphRun<'_, 'a>,
        props: hi::DrawProps<'a>,
        _: &hi::DrawMode,
    ) {
        use hi::font::Glyph;
        use hi::kurbo::Point;
        for g in run.glyphs() {
            let text = match g.as_unicode() {
                Some(hi::hayro_cmap::BfString::Char(c)) => c.to_string(),
                Some(hi::hayro_cmap::BfString::String(s)) => s,
                None => continue,
            };
            if text.is_empty() || text.chars().all(|c| c.is_control()) {
                continue;
            }
            let adv = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(t) => t.advance_width(),
            }
            .filter(|a| *a > 0.0)
            .unwrap_or(500.0) as f64;
            // Glyph space is 1000 units to the em: the box spans the advance, from the
            // descender to the ascender (typical values; fonts don't all say).
            let t = props.transform * g.transform();
            let pts = [(0.0, -220.0), (adv, -220.0), (adv, 900.0), (0.0, 900.0)]
                .map(|(x, y)| t * Point::new(x, y));
            let xs = pts.map(|p| p.x as f32);
            let ys = pts.map(|p| p.y as f32);
            let min = |v: [f32; 4]| v.into_iter().fold(f32::INFINITY, f32::min);
            let max = |v: [f32; 4]| v.into_iter().fold(f32::NEG_INFINITY, f32::max);
            self.chars.push(PdfChar {
                text,
                rect: [min(xs), min(ys), max(xs), max(ys)],
            });
        }
    }
    fn draw_image(&mut self, _: hi::Image<'a, '_>, _: hi::ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The text of characters `from..to` of a page, with spaces where words are apart and
/// line breaks where lines change.
pub fn chars_text(chars: &[PdfChar]) -> String {
    let mut out = String::new();
    let mut prev: Option<&PdfChar> = None;
    for c in chars {
        if let Some(p) = prev {
            let ph = p.rect[3] - p.rect[1];
            let mid = |r: &[f32; 4]| (r[1] + r[3]) / 2.0;
            let same_line = (mid(&c.rect) - mid(&p.rect)).abs() < ph * 0.5;
            if !same_line {
                out.push('\n');
            } else if c.rect[0] - p.rect[2] > ph * 0.15
                && !out.ends_with(' ')
                && !c.text.starts_with(' ')
            {
                out.push(' ');
            }
        }
        out.push_str(&c.text);
        prev = Some(c);
    }
    out
}

// ========================================================================= outline

/// The document's outline, flattened in order (each entry with its depth).
/// Each page's object, to its index (destinations name pages by object).
fn page_ids(pdf: &Pdf) -> HashMap<ObjectIdentifier, usize> {
    (pdf.pages().iter().enumerate())
        .filter_map(|(i, p)| Some((p.raw().obj_id()?, i)))
        .collect()
}

fn read_outline(
    pdf: &Pdf,
    catalog: &Dict<'_>,
    ids: &HashMap<ObjectIdentifier, usize>,
) -> Vec<OutlineItem> {
    let Some(first) = catalog
        .get::<Dict>(b"Outlines")
        .and_then(|o| o.get::<Dict>(b"First"))
    else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    walk_outline(first, 0, catalog, ids, pdf, &mut seen, &mut out);
    out
}

fn walk_outline<'a>(
    first: Dict<'a>,
    depth: usize,
    catalog: &Dict<'a>,
    ids: &HashMap<ObjectIdentifier, usize>,
    pdf: &Pdf,
    seen: &mut HashSet<ObjectIdentifier>,
    out: &mut Vec<OutlineItem>,
) {
    let mut node = Some(first);
    while let Some(n) = node.take() {
        // Broken files can loop; huge ones are cut short.
        if depth > 32 || out.len() > 20_000 || n.obj_id().is_some_and(|id| !seen.insert(id)) {
            return;
        }
        let title = n
            .get::<hs::object::String>(b"Title")
            .map(|s| text_string(s.as_bytes()))
            .unwrap_or_default();
        if let Some(LinkTarget::Page(page, y)) = link_target(&n, catalog, ids, pdf) {
            out.push(OutlineItem {
                title: title.split_whitespace().collect::<Vec<_>>().join(" "),
                depth,
                page,
                y,
            });
        }
        if let Some(kid) = n.get::<Dict>(b"First") {
            walk_outline(kid, depth + 1, catalog, ids, pdf, seen, out);
        }
        node = n.get::<Dict>(b"Next");
    }
}

/// Where an outline entry or a link annotation goes: its /Dest, or its /A action (GoTo
/// or URI).
fn link_target(
    n: &Dict<'_>,
    catalog: &Dict<'_>,
    ids: &HashMap<ObjectIdentifier, usize>,
    pdf: &Pdf,
) -> Option<LinkTarget> {
    let page = |d: Object<'_>| {
        let (p, y) = resolve_dest(d, catalog, ids, pdf, 0)?;
        Some(LinkTarget::Page(p, y))
    };
    if let Some(d) = n.get::<Object>(b"Dest") {
        return page(d);
    }
    let a = n.get::<Dict>(b"A")?;
    match a.get::<hs::object::Name>(b"S")?.as_str() {
        "GoTo" => page(a.get::<Object>(b"D")?),
        "URI" => {
            let u = a.get::<hs::object::String>(b"URI")?;
            let u = String::from_utf8_lossy(u.as_bytes()).trim().to_string();
            (!u.is_empty()).then_some(LinkTarget::Uri(u))
        }
        _ => None,
    }
}

/// A page's link annotations that go somewhere this viewer can follow.
fn page_links(
    page: &hs::page::Page<'_>,
    catalog: &Dict<'_>,
    ids: &HashMap<ObjectIdentifier, usize>,
    pdf: &Pdf,
) -> Vec<PdfLink> {
    let Some(annots) = page.raw().get::<Array>(b"Annots") else {
        return vec![];
    };
    let to_top_left = page.initial_transform(true).to_kurbo();
    let mut out = Vec::new();
    for a in annots.iter::<Dict>().take(5000) {
        let is_link = a
            .get::<hs::object::Name>(b"Subtype")
            .is_some_and(|s| s.as_str() == "Link");
        if !is_link {
            continue;
        }
        let Some(r) = a.get::<Array>(b"Rect") else {
            continue;
        };
        let v: Vec<f32> = r.iter::<Object>().filter_map(|o| o.into_f32()).collect();
        let [x0, y0, x1, y1] = v[..] else { continue };
        let Some(target) = link_target(&a, catalog, ids, pdf) else {
            continue;
        };
        let p0 = to_top_left * hi::kurbo::Point::new(x0 as f64, y0 as f64);
        let p1 = to_top_left * hi::kurbo::Point::new(x1 as f64, y1 as f64);
        let rect = [
            p0.x.min(p1.x) as f32,
            p0.y.min(p1.y) as f32,
            p0.x.max(p1.x) as f32,
            p0.y.max(p1.y) as f32,
        ];
        if rect[2] - rect[0] > 0.5 && rect[3] - rect[1] > 0.5 {
            out.push(PdfLink { rect, target });
        }
    }
    out
}

/// Where a destination points: its page, and how far down it (points from the top).
fn resolve_dest(
    d: Object<'_>,
    catalog: &Dict<'_>,
    ids: &HashMap<ObjectIdentifier, usize>,
    pdf: &Pdf,
    hops: usize,
) -> Option<(usize, Option<f32>)> {
    if hops > 4 {
        return None;
    }
    let named = |key: &[u8]| -> Option<Object<'_>> {
        catalog
            .get::<Dict>(b"Dests")
            .and_then(|ds| ds.get::<Object>(key))
            .or_else(|| {
                let tree = catalog.get::<Dict>(b"Names")?.get::<Dict>(b"Dests")?;
                name_tree_get(&tree, key, 0)
            })
    };
    match d {
        Object::Array(a) => explicit_dest(&a, ids, pdf),
        Object::Name(n) => resolve_dest(named(n.as_ref())?, catalog, ids, pdf, hops + 1),
        Object::String(s) => resolve_dest(named(s.as_bytes())?, catalog, ids, pdf, hops + 1),
        Object::Dict(dd) => resolve_dest(dd.get::<Object>(b"D")?, catalog, ids, pdf, hops + 1),
        _ => None,
    }
}

/// `[page /XYZ left top zoom]`, `[page /FitH top]`, …
fn explicit_dest(
    a: &Array<'_>,
    ids: &HashMap<ObjectIdentifier, usize>,
    pdf: &Pdf,
) -> Option<(usize, Option<f32>)> {
    let page = match a.raw_iter().next()? {
        MaybeRef::Ref(r) => *ids.get(&ObjectIdentifier::from(r))?,
        MaybeRef::NotRef(o) => o.into_i32().filter(|n| *n >= 0)? as usize,
    };
    let items: Vec<Object<'_>> = a.iter::<Object>().collect();
    let kind = items.get(1).cloned().and_then(|o| o.into_name());
    let top = match kind.as_ref().map(|k| k.as_str()) {
        Some("XYZ") => items.get(3),
        Some("FitH" | "FitBH") => items.get(2),
        Some("FitR") => items.get(5),
        _ => None,
    }
    .cloned()
    .and_then(|o| o.into_f32());
    let pg = pdf.pages().get(page)?;
    // From the page's user space to points from its top (as `initial_transform` does
    // for the common, unrotated case).
    let y = top.map(|t| {
        let crop = pg.intersected_crop_box();
        let (_, h) = pg.base_dimensions();
        (h - (t - crop.y0 as f32)).clamp(0.0, h)
    });
    Some((page, y))
}

/// A key's value in a name tree.
fn name_tree_get<'a>(tree: &Dict<'a>, key: &[u8], depth: usize) -> Option<Object<'a>> {
    if depth > 16 {
        return None;
    }
    if let Some(names) = tree.get::<Array>(b"Names") {
        let v: Vec<Object<'a>> = names.iter::<Object>().collect();
        for pair in v.chunks(2) {
            if let [Object::String(k), val] = pair
                && k.as_bytes() == key
            {
                return Some(val.clone());
            }
        }
    }
    let kids = tree.get::<Array>(b"Kids")?;
    kids.iter::<Dict>()
        .find_map(|kid| name_tree_get(&kid, key, depth + 1))
}

/// A PDF text string: UTF-16BE with a byte-order mark, UTF-8 with one, or
/// PDFDocEncoding (Latin-1 for the characters that matter here).
fn text_string(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    b.iter()
        .map(|&c| match c {
            0x18 => '˘',
            0x84 => '—',
            0x85 => '–',
            0x8D => '“',
            0x8E => '”',
            0x8F => '‘',
            0x90 => '’',
            0x80 => '•',
            0x83 => '…',
            _ => c as char,
        })
        .collect()
}

#[cfg(test)]
pub mod test_pdf {
    /// A small valid PDF: one US Letter page per entry, each with its text in Helvetica
    /// near the top left (and a black bar under it, so tests can find ink).
    pub fn make(pages: &[&str]) -> Vec<u8> {
        make_outlined(pages, &[])
    }

    /// The same, with an outline: (title, page, depth) in order; each points at its
    /// page's text line (700 points up from the bottom).
    pub fn make_outlined(pages: &[&str], outline: &[(&str, usize, usize)]) -> Vec<u8> {
        make_full(pages, outline, &[])
    }

    /// A link on page `.0`: over the black bar (`72 600 540 640`) when `.1` is true, else
    /// over the text's first word; `.2` is `#N` (page N's text line) or a URI.
    pub type Link<'a> = (usize, bool, &'a str);

    pub fn make_full(pages: &[&str], outline: &[(&str, usize, usize)], links: &[Link]) -> Vec<u8> {
        let n = pages.len();
        // Objects: 1 catalog, 2 pages, 3 font, then per page: page, contents.
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            format!(
                "<< /Type /Pages /Count {n} /Kids [{}] >>",
                (0..n)
                    .map(|i| format!("{} 0 R", 4 + 2 * i))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        for (i, text) in pages.iter().enumerate() {
            let content = format!(
                "BT /F1 36 Tf 72 700 Td ({}) Tj ET 0 g 72 600 468 40 re f",
                text.replace('\\', "\\\\")
                    .replace('(', "\\(")
                    .replace(')', "\\)")
            );
            let annots: Vec<String> = (links.iter())
                .filter(|l| l.0 == i)
                .map(|&(_, bar, to)| {
                    let rect = if bar {
                        "72 600 540 640"
                    } else {
                        "70 690 160 740"
                    };
                    let what = match to.strip_prefix('#') {
                        Some(p) => format!(
                            "/Dest [{} 0 R /XYZ 0 740 null]",
                            4 + 2 * p.parse::<usize>().unwrap()
                        ),
                        None => format!("/A << /S /URI /URI ({to}) >>"),
                    };
                    format!(
                        "<< /Type /Annot /Subtype /Link /Rect [{rect}] /Border [0 0 0] {what} >>"
                    )
                })
                .collect();
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R /Annots [{}] >>",
                5 + 2 * i,
                annots.join(" ")
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
        }
        if !outline.is_empty() {
            // The root, then one object per entry; parents by depth.
            let root = objs.len() + 1;
            let id = |k: usize| root + 1 + k;
            let mut parent = vec![root; outline.len()];
            let mut stack: Vec<usize> = vec![];
            for (k, (_, _, d)) in outline.iter().enumerate() {
                stack.truncate(*d);
                parent[k] = stack.last().map(|&p| id(p)).unwrap_or(root);
                stack.push(k);
            }
            let kids = |par: usize| -> Vec<usize> {
                (0..outline.len()).filter(|&k| parent[k] == par).collect()
            };
            let top = kids(root);
            objs.push(format!(
                "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>",
                id(top[0]),
                id(*top.last().unwrap()),
                outline.len()
            ));
            for (k, (title, page, _)) in outline.iter().enumerate() {
                let sib = kids(parent[k]);
                let at = sib.iter().position(|&x| x == k).unwrap();
                let mut d = format!(
                    "<< /Title ({title}) /Parent {} 0 R /Dest [{} 0 R /XYZ 0 700 null]",
                    parent[k],
                    4 + 2 * page
                );
                if at > 0 {
                    d.push_str(&format!(" /Prev {} 0 R", id(sib[at - 1])));
                }
                if at + 1 < sib.len() {
                    d.push_str(&format!(" /Next {} 0 R", id(sib[at + 1])));
                }
                let ch = kids(id(k));
                if !ch.is_empty() {
                    d.push_str(&format!(
                        " /First {} 0 R /Last {} 0 R /Count {}",
                        id(ch[0]),
                        id(*ch.last().unwrap()),
                        ch.len()
                    ));
                }
                d.push_str(" >>");
                objs.push(d);
            }
            objs[0] = format!("<< /Type /Catalog /Pages 2 0 R /Outlines {root} 0 R >>");
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = vec![];
        for (k, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", k + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .bytes(),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(d: &mut PdfDoc, mut done: impl FnMut(&mut PdfDoc, Vec<Rendered>) -> bool) {
        let t = Instant::now();
        loop {
            let got = d.poll();
            if done(d, got) {
                return;
            }
            assert!(t.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn reads_sizes_and_renders_pages() {
        let dir = std::env::temp_dir().join(format!("farsub-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("two.pdf");
        std::fs::write(&f, test_pdf::make(&["One", "Two"])).unwrap();
        assert!(is_pdf(&f));
        let mut d = PdfDoc::open(&f, || {});
        wait(&mut d, |d, _| !matches!(d.load, Load::Loading));
        assert_eq!(d.sizes(), vec![(612.0, 792.0), (612.0, 792.0)]);
        d.want(vec![(1, 0.5)]);
        let mut page = None;
        wait(&mut d, |_, got| {
            page = got.into_iter().next();
            page.is_some()
        });
        let p = page.unwrap();
        assert_eq!((p.page, p.size), (1, [306, 396]));
        assert_eq!(p.rgba.len(), 306 * 396 * 4);
        // White paper, and the black bar (y 600..640 in points from the bottom).
        let px = |x: usize, y: usize| &p.rgba[(y * 306 + x) * 4..][..4];
        assert_eq!(px(5, 5), &[255, 255, 255, 255]);
        assert_eq!(px(150, 396 - 310), &[0, 0, 0, 255]);
        // Not a PDF: says so.
        let bad = dir.join("bad.pdf");
        std::fs::write(&bad, b"hello").unwrap();
        let mut d = PdfDoc::open(&bad, || {});
        wait(&mut d, |d, _| !matches!(d.load, Load::Loading));
        assert!(matches!(&d.load, Load::Failed(e) if e.contains("valid")));
        // Magic bytes count without the extension.
        let named = dir.join("paper");
        std::fs::write(&named, test_pdf::make(&["x"])).unwrap();
        assert!(is_pdf(&named));
        assert!(!is_pdf(&dir.join("missing.txt")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_links() {
        let dir = std::env::temp_dir().join(format!("farsub-pdflinks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("l.pdf");
        let links = [(0, true, "#1"), (0, false, "https://example.com/a")];
        std::fs::write(&f, test_pdf::make_full(&["One", "Two"], &[], &links)).unwrap();
        let mut d = PdfDoc::open(&f, || {});
        wait(&mut d, |d, _| matches!(d.load, Load::Ready(_)));
        d.want_text(0);
        wait(&mut d, |d, _| d.links.contains_key(&0));
        let l = &d.links[&0];
        assert_eq!(l.len(), 2);
        // 72 600 540 640 in PDF space: from the top of a 792-point page.
        assert_eq!(l[0].rect, [72.0, 152.0, 540.0, 192.0]);
        assert_eq!(l[0].target, LinkTarget::Page(1, Some(52.0)));
        assert_eq!(l[1].target, LinkTarget::Uri("https://example.com/a".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_outline_and_the_text() {
        let dir = std::env::temp_dir().join(format!("farsub-pdftext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("book.pdf");
        let bytes = test_pdf::make_outlined(
            &["Intro", "Hello World", "The End"],
            &[
                ("Intro", 0, 0),
                ("Part (one)", 1, 0),
                ("Sub", 1, 1),
                ("End", 2, 0),
            ],
        );
        std::fs::write(&f, bytes).unwrap();
        let mut d = PdfDoc::open(&f, || {});
        wait(&mut d, |d, _| !matches!(d.load, Load::Loading));
        let o = &d.info().unwrap().outline;
        let got: Vec<(&str, usize, usize)> = o
            .iter()
            .map(|i| (i.title.as_str(), i.page, i.depth))
            .collect();
        assert_eq!(
            got,
            vec![
                ("Intro", 0, 0),
                ("Part (one)", 1, 0),
                ("Sub", 1, 1),
                ("End", 2, 0)
            ]
        );
        assert_eq!(o[1].y, Some(92.0), "700 up from the bottom of 792");
        d.want_text(1);
        wait(&mut d, |d, _| d.text.contains_key(&1));
        let chars = d.text[&1].clone();
        let s: String = chars.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(s, "Hello World");
        assert_eq!(chars_text(&chars), "Hello World");
        // Boxes: the line's baseline is at 92 from the top, 36pt text from x = 72.
        let h = &chars[0].rect;
        assert!((h[0] - 72.0).abs() < 0.5, "{h:?}");
        assert!(h[1] < 92.0 - 25.0 && h[3] > 92.0, "{h:?}");
        let w = h[2] - h[0];
        assert!((w - 26.0).abs() < 1.5, "H is 722/1000 em: {w}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
