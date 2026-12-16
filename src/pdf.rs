//! PDF files: a background thread reads one and renders its pages on request (hayro, a
//! pure-Rust rasterizer). The GUI draws what comes back (see `gui/pdf_view.rs`).
//!
//! hayro's documents and caches aren't `Send`, so each open PDF has its own thread that
//! owns them; it ends when the `PdfDoc` is dropped.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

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

enum Reply {
    /// The document opened: each page's size in points (as shown, rotation applied).
    Loaded(Vec<(f32, f32)>),
    Failed(String),
    Page(Rendered),
}

/// The state of one open PDF, as the GUI sees it.
pub enum Load {
    Loading,
    Ready(Vec<(f32, f32)>),
    Failed(String),
}

pub struct PdfDoc {
    /// The file as read (a change on disk means reading it again).
    pub stamp: Option<crate::fileops::DiskStamp>,
    pub load: Load,
    want: Sender<Vec<(usize, f32)>>,
    replies: Receiver<Reply>,
    /// The last list of wanted pages sent (not sent again while it doesn't change).
    sent: Vec<(usize, f32)>,
}

impl PdfDoc {
    /// Start reading `path` in the background; `wake` is called whenever something
    /// arrives (to redraw the window).
    pub fn open(path: &Path, wake: impl Fn() + Send + 'static) -> PdfDoc {
        let (want_tx, want_rx) = channel::<Vec<(usize, f32)>>();
        let (tx, replies) = channel();
        let stamp = crate::fileops::DiskStamp::of(path);
        let p = path.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("pdf".into())
            .spawn(move || worker(&p, want_rx, tx, wake));
        let load = match spawned {
            Ok(_) => Load::Loading,
            Err(e) => Load::Failed(format!("couldn't start a thread: {e}")),
        };
        PdfDoc {
            stamp,
            load,
            want: want_tx,
            replies,
            sent: Vec::new(),
        }
    }

    /// Pages rendered since the last call (the document's size arrives here too).
    pub fn poll(&mut self) -> Vec<Rendered> {
        let mut out = Vec::new();
        while let Ok(r) = self.replies.try_recv() {
            match r {
                Reply::Loaded(sizes) => self.load = Load::Ready(sizes),
                Reply::Failed(e) => self.load = Load::Failed(e),
                Reply::Page(p) => out.push(p),
            }
        }
        out
    }

    /// The pages to render, most wanted first, each at its scale (pixels per point).
    /// Replaces the previous list: pages scrolled away before their turn are skipped.
    pub fn want(&mut self, pages: Vec<(usize, f32)>) {
        if pages != self.sent {
            let _ = self.want.send(pages.clone());
            self.sent = pages;
        }
    }

    #[cfg(test)]
    pub fn sizes(&self) -> &[(f32, f32)] {
        match &self.load {
            Load::Ready(s) => s,
            _ => &[],
        }
    }
}

fn worker(
    path: &Path,
    want: Receiver<Vec<(usize, f32)>>,
    tx: Sender<Reply>,
    wake: impl Fn() + Send + 'static,
) {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_syntax::Pdf;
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
                hayro::hayro_syntax::LoadPdfError::Decryption(_) => {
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
    if !send(Reply::Loaded(sizes)) {
        return;
    }
    let cache = hayro::RenderCache::new();
    let settings = InterpreterSettings::default();
    let mut todo: Vec<(usize, f32)> = Vec::new();
    loop {
        // Wait for work, then take the newest list.
        if todo.is_empty() {
            match want.recv() {
                Ok(l) => todo = l,
                Err(_) => return,
            }
        }
        loop {
            match want.try_recv() {
                Ok(l) => todo = l,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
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

#[cfg(test)]
pub mod test_pdf {
    /// A small valid PDF: one US Letter page per entry, each with its text in Helvetica
    /// near the top left (and a black bar under it, so tests can find ink).
    pub fn make(pages: &[&str]) -> Vec<u8> {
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
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * i
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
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
        assert_eq!(d.sizes(), &[(612.0, 792.0), (612.0, 792.0)]);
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
}
