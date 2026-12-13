//! The bracket matching the one at the cursor: by the syntax tree when the file has one
//! (so brackets in strings and comments don't pair up with code), else by counting.

use crate::editor::{Buffer, Pos, byte_idx};

const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
/// How far counting looks for a partner (characters).
const SCAN_LIMIT: usize = 1_000_000;

/// The bracket next to the cursor (the one after it, else the one before) and its partner.
pub fn matching(b: &Buffer) -> Option<(Pos, Pos)> {
    let c = b.cursor;
    let line = b.lines.get(c.line)?;
    let at = |col: usize| line.chars().nth(col).filter(|ch| bracket(*ch).is_some());
    let here = match at(c.col) {
        Some(ch) => (Pos { line: c.line, col: c.col }, ch),
        None => {
            let col = c.col.checked_sub(1)?;
            (Pos { line: c.line, col }, at(col)?)
        }
    };
    let partner = match b.hl.current_tree() {
        Some(tree) => by_tree(b, tree, here.0, here.1)?,
        None => by_counting(&b.lines, here.0, here.1)?,
    };
    Some((here.0, partner))
}

/// (open, close, true when `ch` is the opening one)
fn bracket(ch: char) -> Option<(char, char, bool)> {
    PAIRS.iter().find_map(|&(o, cl)| {
        (ch == o).then_some((o, cl, true)).or((ch == cl).then_some((o, cl, false)))
    })
}

fn by_tree(b: &Buffer, tree: &tree_sitter::Tree, pos: Pos, ch: char) -> Option<Pos> {
    let line = &b.lines[pos.line];
    let byte = byte_idx(line, pos.col);
    let p = tree_sitter::Point { row: pos.line, column: byte };
    let q = tree_sitter::Point { row: pos.line, column: byte + ch.len_utf8() };
    let node = tree.root_node().descendant_for_point_range(p, q)?;
    let kind = node.kind();
    if kind != ch.to_string() {
        // Inside a string or a comment: not code, no partner. Elsewhere (a grammar that
        // keeps brackets in a bigger token, like Markdown text): count.
        let mut n = Some(node);
        for _ in 0..3 {
            let Some(x) = n else { break };
            if x.kind().contains("string") || x.kind().contains("comment") {
                return None;
            }
            n = x.parent();
        }
        return by_counting(&b.lines, pos, ch);
    }
    let (open, close, opening) = bracket(ch)?;
    let parent = node.parent()?;
    let mut cur = parent.walk();
    let kids: Vec<_> = parent.children(&mut cur).collect();
    let me = kids.iter().position(|k| k.id() == node.id())?;
    let (o, cl) = (open.to_string(), close.to_string());
    let mut depth = 0i32;
    let order: Box<dyn Iterator<Item = &tree_sitter::Node>> = if opening {
        Box::new(kids[me..].iter())
    } else {
        Box::new(kids[..=me].iter().rev())
    };
    for k in order {
        let (inc, dec) = if opening { (&o, &cl) } else { (&cl, &o) };
        if k.kind() == inc {
            depth += 1;
        } else if k.kind() == dec {
            depth -= 1;
            if depth == 0 {
                let sp = k.start_position();
                let l = b.lines.get(sp.row)?;
                let col = l.get(..sp.column)?.chars().count();
                return Some(Pos { line: sp.row, col });
            }
        }
    }
    None
}

fn by_counting(lines: &[String], pos: Pos, ch: char) -> Option<Pos> {
    let (open, close, opening) = bracket(ch)?;
    let mut depth = 0i32;
    let mut seen = 0usize;
    let mut step = |c: char, at: Pos| -> Option<Option<Pos>> {
        seen += 1;
        if seen > SCAN_LIMIT {
            return Some(None);
        }
        let (inc, dec) = if opening { (open, close) } else { (close, open) };
        if c == inc {
            depth += 1;
        } else if c == dec {
            depth -= 1;
            if depth == 0 {
                return Some(Some(at));
            }
        }
        None
    };
    if opening {
        for (ln, l) in lines.iter().enumerate().skip(pos.line) {
            let skip = if ln == pos.line { pos.col } else { 0 };
            for (col, c) in l.chars().enumerate().skip(skip) {
                if let Some(r) = step(c, Pos { line: ln, col }) {
                    return r;
                }
            }
        }
    } else {
        for ln in (0..=pos.line).rev() {
            let chars: Vec<char> = lines[ln].chars().collect();
            let end = if ln == pos.line { pos.col + 1 } else { chars.len() };
            for col in (0..end.min(chars.len())).rev() {
                if let Some(r) = step(chars[col], Pos { line: ln, col }) {
                    return r;
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn counting_pairs_nested_brackets_across_lines() {
        let l = v(&["fn f(a: [u8; 2]) {", "    g(a[0]);", "}"]);
        let p = |line, col| Pos { line, col };
        assert_eq!(by_counting(&l, p(0, 4), '('), Some(p(0, 15)));
        assert_eq!(by_counting(&l, p(0, 15), ')'), Some(p(0, 4)));
        assert_eq!(by_counting(&l, p(0, 17), '{'), Some(p(2, 0)));
        assert_eq!(by_counting(&l, p(2, 0), '}'), Some(p(0, 17)));
        assert_eq!(by_counting(&l, p(1, 7), '['), Some(p(1, 9)));
        assert_eq!(by_counting(&v(&["(("]), p(0, 1), '('), None);
    }
}
