//! App: completion popup.

use super::*;

impl App {
    // ===================================================================== completion popup

    pub(super) fn comp_move(&mut self, d: isize) {
        if let Some(c) = &mut self.completion {
            if c.shown.is_empty() {
                return;
            }
            let n = c.shown.len() as isize;
            c.sel = Some(match c.sel {
                None if d > 0 => 0,
                None => (n - 1) as usize,
                Some(s) if d.abs() == 1 => (s as isize + d).rem_euclid(n) as usize,
                Some(s) => (s as isize + d).clamp(0, n - 1) as usize,
            });
        }
    }

    pub(super) fn comp_refilter(&mut self) {
        let Some(b) = self.buffers.get(self.cur) else {
            return;
        };
        let Some(c) = &mut self.completion else {
            return;
        };
        let prefix = b.text_range(c.start, b.cursor).to_lowercase();
        let matcher = fuzzy_matcher::skim::SkimMatcherV2::default();
        use fuzzy_matcher::FuzzyMatcher;
        let mut scored: Vec<(i64, usize)> = c
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, it)| {
                if prefix.is_empty() {
                    return Some((0, i));
                }
                // Items that start with what was typed come first, in the server's order
                // (it knows what fits here); the rest by how well they match.
                matcher.fuzzy_match(&it.filter, &prefix).map(|s| {
                    if it.filter.to_lowercase().starts_with(&prefix) {
                        (i64::MAX, i)
                    } else {
                        (s, i)
                    }
                })
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| c.items[a.1].sort.cmp(&c.items[b.1].sort))
        });
        c.shown = scored.into_iter().map(|s| s.1).collect();
        c.sel = None;
        // Nothing matches: the list hides but stays, so deleting the typo shows it again.
    }

    /// The completion list is on screen (open, with something matching).
    pub(super) fn comp_visible(&self) -> bool {
        self.completion
            .as_ref()
            .is_some_and(|c| !c.shown.is_empty())
    }

    #[cfg(test)]
    pub fn comp_visible_for_test(&self) -> bool {
        self.comp_visible()
    }

    #[cfg(test)]
    pub fn comp_accept_for_test(&mut self) {
        self.comp_accept()
    }

    pub(super) fn comp_accept(&mut self) {
        let Some(c) = self.completion.take() else {
            return;
        };
        let Some(item) = c
            .sel
            .and_then(|s| c.shown.get(s))
            .and_then(|&i| c.items.get(i))
            .cloned()
        else {
            return;
        };
        let Some(b) = self.buf_mut() else { return };
        let start = item
            .edit_start
            .filter(|s| s.line == b.cursor.line && s.col <= b.cursor.col)
            .unwrap_or(c.start);
        let end = b.cursor;
        // Also swallow the rest of the identifier to the right of the cursor.
        let end = b
            .word_bounds(end)
            .map(|(_, e)| e)
            .filter(|e| *e > end)
            .unwrap_or(end);
        // Where `start` ends up once the additional edits (imports) before it are made;
        // ones after it don't move it.
        let mut line = start.line as isize;
        let mut col = start.col;
        for (s, e, t) in &item.additional {
            if (e.line, e.col) > (start.line, start.col) {
                continue;
            }
            let nl = t.matches('\n').count();
            line += nl as isize - (e.line - s.line) as isize;
            if e.line == start.line {
                let last = t.rsplit('\n').next().unwrap_or("").chars().count();
                col = start.col - e.col + last + if nl == 0 { s.col } else { 0 };
            }
        }
        let insert = if item.adjust_indent {
            b.indent_inserted(start, &item.insert)
        } else {
            item.insert.clone()
        };
        let mut edits = vec![(start, end, insert.clone())];
        edits.extend(item.additional.iter().cloned());
        b.apply_edits(edits);
        let end = crate::editor::end_of(Pos::new(line.max(0) as usize, col), &insert);
        b.goto(end);
    }
}
