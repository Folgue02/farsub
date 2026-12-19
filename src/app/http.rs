//! App: HTTP: Run Request — send the request under the caret in an `.http` file and show
//! the response in a tab beside it. See docs/spec/http-files.md.

use super::*;

/// An `.http` or `.rest` file, or a buffer set to the HTTP syntax.
pub(super) fn is_http(b: &Buffer) -> bool {
    b.path
        .as_ref()
        .and_then(|p| p.extension())
        .is_some_and(|e| e.eq_ignore_ascii_case("http") || e.eq_ignore_ascii_case("rest"))
        || b.hl.syntax == "http"
}

impl App {
    pub(super) fn run_request(&mut self) {
        let Some(b) = self.buf() else { return };
        if b.response_of.is_some() {
            return self.msg("Run Request works in the .http file, not in its response");
        }
        if !is_http(b) {
            return self.msg("Run Request is for .http files");
        }
        let dir = b
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        let id = b.id;
        let req = match crate::http::request_at(&b.lines, b.cursor.line, dir.as_deref(), &|n| {
            std::env::var(n).ok()
        }) {
            Ok(r) => r,
            Err(e) => return self.msg(e),
        };
        self.msg(format!("Sending {}…", req.label()));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (out, took) = crate::http::send(&req);
            let _ = tx.send(AppEvent::HttpDone(id, Box::new(req), out, took));
        });
    }

    pub(super) fn on_http_done(
        &mut self,
        src: usize,
        req: crate::http::Request,
        out: crate::http::Outcome,
        took: std::time::Duration,
    ) {
        let text = crate::http::format(&req, &out, took);
        let status = match &out {
            crate::http::Outcome::Response { status_line, .. } => format!(
                "{}: {} ({} ms)",
                req.label(),
                status_line
                    .split_once(' ')
                    .map_or(status_line.as_str(), |s| s.1),
                took.as_millis()
            ),
            crate::http::Outcome::Failed(e) => format!("{}: no response: {e}", req.label()),
        };
        let title = format!("Response · {}", req.label());
        let src_i = self.buf_index(src);
        let (syntax, grammar) = self.syntax_for(Some(Path::new("response.http")), "");
        let ri = match self.buffers.iter().position(|b| b.response_of == Some(src)) {
            Some(ri) => ri,
            None => {
                let id = self.next_buf_id;
                self.next_buf_id += 1;
                let mut b = Buffer::from_text(id, None, "", HlCache::new(String::new()));
                b.read_only = true;
                b.response_of = Some(src);
                // Beside the file: the group to its right, else the one to its left.
                let g = src_i.map_or(0, |i| self.buffers[i].group);
                b.group = if g + 1 < MAX_GROUPS { g + 1 } else { g - 1 };
                if b.group >= self.layout {
                    self.set_layout(b.group + 1);
                }
                // Not push_buffer, which puts it in the current group.
                self.buffers.push(b);
                self.buffers.len() - 1
            }
        };
        let b = &mut self.buffers[ri];
        b.title = Some(title);
        b.lines = text.split('\n').map(String::from).collect();
        if b.lines.len() > 1 && b.lines.last().is_some_and(String::is_empty) {
            b.lines.pop();
        }
        b.version += 1;
        b.text_gen += 1;
        b.cursor = Pos::default();
        b.anchor = None;
        b.scroll_y = 0;
        b.scroll_row = 0;
        b.scroll_px = 0.0;
        b.hl.reset(syntax, grammar);
        let (rid, g) = (b.id, b.group);
        self.group_active[g] = Some(rid);
        // Keep the caret in the .http file, to send the next request.
        if let Some(si) = self.buf_index(src) {
            self.set_cur(si);
        }
        self.msg(status);
    }
}
