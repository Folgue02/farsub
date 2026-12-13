//! App: File: Fill From URL — replace the current file's text with what a GET request to
//! a URL returns (asking first when the file isn't empty).

use super::*;
use std::io::Read;

/// Responses larger than this aren't put in a buffer.
const MAX_BYTES: u64 = 50 * 1024 * 1024;

impl App {
    pub(super) fn fill_from_url_prompt(&mut self) {
        let Some(b) = self.buf() else { return };
        if b.read_only {
            return self.msg("This file is read-only");
        }
        let id = b.id;
        self.prompt("Fill this file with the contents of URL", "", PromptKind::FillUrl(id));
    }

    /// The URL was typed: fetch it, after asking when the file has text to lose.
    pub(super) fn fill_from_url(&mut self, id: usize, url: String) {
        if url.is_empty() {
            return;
        }
        // A bare host or path means https.
        let url = if url.contains("://") { url } else { format!("https://{url}") };
        let Some(b) = self.buf_index(id).map(|i| &self.buffers[i]) else {
            return;
        };
        if b.lines.iter().any(|l| !l.is_empty()) || b.lines.len() > 1 {
            let name = b.name();
            self.modal = Some(Modal::Confirm(Confirm {
                message: format!("{name} isn't empty. Replace its contents with {url}? (y/n)"),
                kind: ConfirmKind::FillFromUrl(id, url),
            }));
            return;
        }
        self.fetch_url(id, url);
    }

    /// GET the URL in the background; `on_fetched` fills the buffer.
    pub(super) fn fetch_url(&mut self, id: usize, url: String) {
        self.msg(format!("Fetching {url}…"));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = get_text(&url);
            let _ = tx.send(AppEvent::Fetched(id, url, r));
        });
    }

    pub(super) fn on_fetched(&mut self, id: usize, url: String, r: Result<String, String>) {
        let text = match r {
            Ok(t) => t,
            Err(e) => return self.msg(format!("Fill From URL failed: {e}")),
        };
        let Some(i) = self.buf_index(id) else {
            return self.msg("Fill From URL: the file was closed");
        };
        let b = &mut self.buffers[i];
        let text = text.replace("\r\n", "\n");
        let last = b.lines.len() - 1;
        let end = Pos { line: last, col: b.lines[last].chars().count() };
        // One undo step brings the old text back.
        b.apply_edits(vec![(Pos { line: 0, col: 0 }, end, text)]);
        b.cursor = Pos { line: 0, col: 0 };
        b.anchor = None;
        b.scroll_y = 0;
        let n = b.lines.len();
        self.msg(format!("Filled from {url} ({n} lines)"));
    }
}

/// The response body as text: an HTTP error, a body over `MAX_BYTES` or one that isn't
/// text is an error.
fn get_text(url: &str) -> Result<String, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "farsub")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, r) => format!("{url}: HTTP {code} {}", r.status_text()),
            e => format!("{url}: {e}"),
        })?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{url}: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{url} is larger than {} MB", MAX_BYTES / 1024 / 1024));
    }
    match crate::encoding::decode(&bytes) {
        Some((text, _)) => Ok(text),
        None => Err(format!("{url} returned binary data, not text")),
    }
}
