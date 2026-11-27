//! App: LSP signature help (the parameter hints popup).

use super::*;

/// The innermost `(` before `at` that isn't closed before it (up to 50 lines back).
pub(super) fn call_open(b: &Buffer, at: Pos) -> Option<Pos> {
    let mut depth = 0usize;
    let first = at.line.saturating_sub(50);
    for line in (first..=at.line.min(b.lines.len().saturating_sub(1))).rev() {
        let chars: Vec<char> = b.lines[line].chars().collect();
        let end = if line == at.line {
            at.col.min(chars.len())
        } else {
            chars.len()
        };
        for col in (0..end).rev() {
            match chars[col] {
                ')' => depth += 1,
                '(' if depth == 0 => return Some(Pos::new(line, col)),
                '(' => depth -= 1,
                _ => {}
            }
        }
    }
    None
}

/// A UTF-16 offset in `s` as a char index.
fn utf16_to_char(s: &str, off: u32) -> usize {
    let mut n = 0;
    for (i, c) in s.chars().enumerate() {
        if n >= off as usize {
            return i;
        }
        n += c.len_utf16();
    }
    s.chars().count()
}

fn doc_lines(d: Option<lt::Documentation>) -> Vec<String> {
    match d {
        Some(lt::Documentation::String(s)) => markdown_to_lines(&s),
        Some(lt::Documentation::MarkupContent(m)) => markdown_to_lines(&m.value),
        None => vec![],
    }
}

impl App {
    /// Ask for signature help at the caret. `context` is the request's SignatureHelpContext.
    fn request_signature(&mut self, context: Value, manual: bool) {
        let update = context["triggerKind"] == 3;
        let Some(b) = self.buf() else { return };
        let (buf, pos) = (b.id, b.cursor);
        let open = call_open(b, pos);
        self.lsp_request_at(
            "textDocument/signatureHelp",
            json!({ "context": context }),
            Pending::SignatureHelp {
                buf,
                pos,
                open,
                manual,
                update,
            },
            "signatureHelpProvider",
            pos,
            manual,
        );
    }

    /// The Show Parameter Hints command.
    pub(super) fn show_signature_help(&mut self) {
        let retrigger = self.signature.is_some();
        self.request_signature(json!({"triggerKind": 1, "isRetrigger": retrigger}), true);
    }

    /// After a character is typed: one of the server's trigger characters (or, while the
    /// popup is open, a retrigger one) asks for signature help.
    pub(super) fn signature_typed(&mut self, ch: char) {
        let Some(b) = self.buf() else { return };
        let Some(c) = b.lsp_client.and_then(|c| self.lsp.clients.get(&c)) else {
            return;
        };
        let open = self.signature.is_some();
        let hit = |t: &Vec<String>| t.iter().any(|t| t.ends_with(ch));
        if !(hit(&c.sig_triggers) || open && hit(&c.sig_retriggers)) {
            return;
        }
        let cursor = b.cursor;
        if let Some(s) = &mut self.signature {
            s.at = cursor;
        }
        self.request_signature(
            json!({"triggerKind": 2, "triggerCharacter": ch.to_string(), "isRetrigger": open}),
            false,
        );
    }

    /// Keep the popup on the caret's call: close it when the caret leaves the call (a `)`
    /// closed it, the caret moved out, another file), ask again when it moves inside it
    /// (the active parameter may have changed). Cheap; run after keys and every frame.
    pub fn signature_sync(&mut self) {
        let Some(s) = &self.signature else { return };
        let Some(b) = self.buf().filter(|b| b.id == s.buf_id) else {
            self.signature = None;
            return;
        };
        if self.focus != Focus::Editor || self.modal.is_some() {
            self.signature = None;
            return;
        }
        let cursor = b.cursor;
        if cursor == s.at {
            return;
        }
        if s.open.is_none() || call_open(b, cursor) != s.open {
            self.signature = None;
            return;
        }
        if let Some(s) = &mut self.signature {
            s.at = cursor;
        }
        self.request_signature(json!({"triggerKind": 3, "isRetrigger": true}), false);
    }

    pub(super) fn on_signature_help(
        &mut self,
        buf: usize,
        pos: Pos,
        open: Option<Pos>,
        manual: bool,
        result: Value,
    ) {
        let Some(bi) = self.buf_index(buf) else {
            return;
        };
        if bi != self.cur || self.focus != Focus::Editor || self.modal.is_some() {
            return;
        }
        let b = &self.buffers[bi];
        // Still in the same call (the caret may have moved on inside it: it's asked again).
        let same = match open {
            Some(_) => call_open(b, b.cursor) == open,
            None => b.cursor == pos,
        };
        if !same {
            return;
        }
        let help = serde_json::from_value::<Option<lt::SignatureHelp>>(result)
            .ok()
            .flatten()
            .filter(|h| !h.signatures.is_empty());
        let Some(help) = help else {
            self.signature = None;
            if manual {
                self.msg("No signature help here");
            }
            return;
        };
        let n = help.signatures.len();
        let i = (help.active_signature.unwrap_or(0) as usize).min(n - 1);
        let sig = help.signatures.into_iter().nth(i).unwrap();
        let params = sig.parameters.unwrap_or_default();
        let active = sig.active_parameter.or(help.active_parameter).unwrap_or(0) as usize;
        let param = params.into_iter().nth(active);
        let range = param.as_ref().and_then(|p| match &p.label {
            lt::ParameterLabel::LabelOffsets([a, z]) => {
                Some((utf16_to_char(&sig.label, *a), utf16_to_char(&sig.label, *z)))
            }
            lt::ParameterLabel::Simple(name) if !name.is_empty() => {
                let byte = sig.label.find(name.as_str())?;
                let a = sig.label[..byte].chars().count();
                Some((a, a + name.chars().count()))
            }
            _ => None,
        });
        let mut doc = doc_lines(param.and_then(|p| p.documentation));
        let sig_doc = doc_lines(sig.documentation);
        if !doc.is_empty() && !sig_doc.is_empty() {
            doc.push(String::new());
        }
        doc.extend(sig_doc);
        // Keep where it was last asked for (a newer request may be on its way).
        let at = self.signature.as_ref().map_or(pos, |s| s.at);
        self.signature = Some(SignatureHelp {
            buf_id: buf,
            open,
            at,
            label: sig.label,
            active: range,
            count: (n > 1).then(|| format!("{}/{n}", i + 1)),
            doc,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_open_paren_of_the_call() {
        let b = Buffer::from_text(
            1,
            None,
            "f(a, g(b), c\n  d)",
            crate::highlight::HlCache::new("Plain Text".into()),
        );
        assert_eq!(call_open(&b, Pos::new(0, 2)), Some(Pos::new(0, 1)));
        assert_eq!(call_open(&b, Pos::new(0, 8)), Some(Pos::new(0, 6)));
        assert_eq!(call_open(&b, Pos::new(0, 11)), Some(Pos::new(0, 1)));
        assert_eq!(call_open(&b, Pos::new(1, 2)), Some(Pos::new(0, 1)));
        assert_eq!(call_open(&b, Pos::new(1, 4)), None);
        assert_eq!(call_open(&b, Pos::new(0, 1)), None);
    }

    #[test]
    fn utf16_offsets_become_char_indices() {
        assert_eq!(utf16_to_char("a😀b", 3), 2);
        assert_eq!(utf16_to_char("abc", 9), 3);
    }
}
