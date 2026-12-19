//! Smart indentation: where Enter puts the caret, and which typed characters move their
//! line to the right indentation (`smart_indent`).
//!
//! The text before the caret is read as a list of tokens (words, punctuation, strings;
//! comments dropped), and the new line's indentation comes from the statement around the
//! caret rather than from the line above:
//!
//! - after an opening bracket, one level deeper than the line its statement starts on;
//! - after a braceless `if (…)`, `for (…)`, `while (…)`, `else` or `do`, one level deeper;
//! - after the statement that ends one (or any finished statement), the level its first
//!   line is at, so a single-line body goes back out to its `if`;
//! - after a line ending in an operator (`=`, `+`, `&&`, `=>`, …), one level deeper;
//! - typing a closing bracket first on a line lines it up with the line that opened it,
//!   and `case …:` with the other cases.
//!
//! Python reads its own way: a `:` opens a block, `return`/`pass`/`break`/`continue`/
//! `raise` end one, and `else:`/`elif …:`/`except …:`/`finally:` line up with their `if`
//! or `try`. Languages not listed in [`Lang::of`] keep the plain behavior (the line's own
//! indentation, one level more after an opening bracket).

/// How a language's text is read.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lang {
    /// Indentation-based (Python): blocks open with `:`.
    python: bool,
    /// `if (…)`, `for (…)`, `while (…)`, `else`, `do` may take a single statement without
    /// braces.
    headers: bool,
    /// `'` starts a string (else a character literal, or nothing: Rust's lifetimes).
    sq_string: bool,
    /// Backticks quote strings (JavaScript templates, Go raw strings).
    backtick: bool,
    /// `//` line comments.
    line_comments: bool,
    /// `/* */` block comments.
    block_comments: bool,
    /// `#` line comments.
    hash_comments: bool,
    /// A line starting with `#` is a preprocessor directive (C family).
    directives: bool,
    /// `case …:` and `default:` labels in switch blocks.
    case_labels: bool,
    /// The cases sit at the switch's own level (Go, Swift), not one level in.
    flat_cases: bool,
    /// `public:`, `private:`, `protected:` labels (C++).
    access_labels: bool,
    /// `"…"` strings may span lines (Rust).
    multiline_strings: bool,
    /// `/` may start a regular expression literal (JavaScript family).
    regex: bool,
    /// `r"…"` / `r#"…"#` raw strings (Rust).
    raw_strings: bool,
}

impl Lang {
    /// `c` typed first on a blank line stays at column 0 (a C preprocessor `#`).
    pub fn column_zero(&self, c: char) -> bool {
        self.directives && c == '#'
    }

    /// The rules for a language (FarSub's language names), or None to keep the plain
    /// behavior.
    pub fn of(name: Option<&str>) -> Option<Lang> {
        let name = name?;
        let c_like = Lang {
            line_comments: true,
            block_comments: true,
            ..Default::default()
        };
        let js = Lang {
            headers: true,
            sq_string: true,
            backtick: true,
            case_labels: true,
            regex: true,
            ..c_like
        };
        Some(match name {
            "python" | "starlark" => Lang {
                python: true,
                sq_string: true,
                hash_comments: true,
                ..Default::default()
            },
            "c" | "cuda" | "glsl" => Lang {
                headers: true,
                case_labels: true,
                directives: true,
                ..c_like
            },
            "cpp" => Lang {
                headers: true,
                case_labels: true,
                directives: true,
                access_labels: true,
                ..c_like
            },
            "csharp" => Lang {
                headers: true,
                case_labels: true,
                directives: true,
                ..c_like
            },
            "java" => Lang {
                headers: true,
                case_labels: true,
                ..c_like
            },
            "javascript" | "jsx" | "typescript" | "tsx" => js,
            "php" => Lang {
                headers: true,
                sq_string: true,
                case_labels: true,
                hash_comments: true,
                ..c_like
            },
            "dart" | "groovy" => Lang {
                headers: true,
                sq_string: true,
                case_labels: true,
                ..c_like
            },
            "kotlin" | "scala" => Lang {
                headers: true,
                backtick: true,
                ..c_like
            },
            "solidity" => Lang {
                headers: true,
                sq_string: true,
                ..c_like
            },
            // `if (…) stmt;`, `'…'` strings, `r"…"` raw strings.
            "lakescript" => Lang {
                headers: true,
                sq_string: true,
                raw_strings: true,
                ..c_like
            },
            "zig" => Lang {
                headers: true,
                ..c_like
            },
            "rust" => Lang {
                multiline_strings: true,
                raw_strings: true,
                ..c_like
            },
            "go" => Lang {
                backtick: true,
                case_labels: true,
                flat_cases: true,
                ..c_like
            },
            "swift" => Lang {
                case_labels: true,
                flat_cases: true,
                ..c_like
            },
            "wgsl" | "odin" | "protobuf" | "prisma" | "kdl" => c_like,
            "jsonc" => c_like,
            "json" => Lang::default(),
            "css" => Lang {
                sq_string: true,
                block_comments: true,
                ..Default::default()
            },
            "scss" | "less" => Lang {
                sq_string: true,
                ..c_like
            },
            "terraform" => Lang {
                hash_comments: true,
                ..c_like
            },
            "graphql" => Lang {
                hash_comments: true,
                ..Default::default()
            },
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Word(String),
    Punct(char),
    Str,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: Kind,
    line: usize,
    col: usize,
}

impl Tok {
    fn is(&self, c: char) -> bool {
        self.kind == Kind::Punct(c)
    }
    fn word(&self) -> Option<&str> {
        match &self.kind {
            Kind::Word(w) => Some(w),
            _ => None,
        }
    }
    fn opener(&self) -> bool {
        matches!(self.kind, Kind::Punct('(' | '[' | '{'))
    }
    fn closer(&self) -> bool {
        matches!(self.kind, Kind::Punct(')' | ']' | '}'))
    }
}

/// The text up to a point, read as tokens, with its brackets matched.
struct Doc<'a> {
    lines: &'a [String],
    lang: Lang,
    toks: Vec<Tok>,
    /// For each bracket, its partner (None: unclosed, or not a bracket).
    mate: Vec<Option<usize>>,
    /// For each token, the bracket it is inside (None: top level).
    parent: Vec<Option<usize>>,
    /// Tokens ending a statement besides `;`: `case …:` / `default:` / `public:` colons.
    label_colon: Vec<bool>,
    /// Python: the token starts a logical line.
    line_start: Vec<bool>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Read `lines` up to (`line`, `col`) as tokens. None when that point is inside a comment
/// or a string (where indentation is left alone).
fn lex(lines: &[String], line: usize, col: usize, lang: Lang) -> Option<Vec<Tok>> {
    #[derive(PartialEq)]
    enum State {
        Code,
        Block,
        /// A string closed by this quote (repeated `n` times: Python's `"""`).
        Str(char, usize),
        /// A raw string closed by `"` and this many `#`.
        Raw(usize),
    }
    let mut st = State::Code;
    let mut toks: Vec<Tok> = vec![];
    for (l, text) in lines.iter().enumerate().take(line + 1) {
        let chars: Vec<char> = if l == line {
            text.chars().take(col).collect()
        } else {
            text.chars().collect()
        };
        let mut i = 0;
        if st == State::Code
            && lang.directives
            && chars.iter().find(|c| !c.is_whitespace()) == Some(&'#')
        {
            continue;
        }
        while i < chars.len() {
            let c = chars[i];
            let next = chars.get(i + 1).copied();
            match st {
                State::Block => {
                    if c == '*' && next == Some('/') {
                        st = State::Code;
                        i += 2;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                State::Str(q, n) => {
                    if c == '\\' {
                        i += 2;
                        continue;
                    }
                    if c == q && chars[i..].iter().take(n).filter(|&&x| x == q).count() == n {
                        st = State::Code;
                        i += n;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                State::Raw(hashes) => {
                    if c == '"'
                        && chars[i + 1..]
                            .iter()
                            .take(hashes)
                            .filter(|&&x| x == '#')
                            .count()
                            == hashes
                    {
                        st = State::Code;
                        i += 1 + hashes;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                State::Code => {}
            }
            if c.is_whitespace() {
                i += 1;
                continue;
            }
            if lang.line_comments && c == '/' && next == Some('/') {
                break;
            }
            if lang.hash_comments && c == '#' {
                break;
            }
            if lang.block_comments && c == '/' && next == Some('*') {
                st = State::Block;
                i += 2;
                continue;
            }
            if lang.raw_strings && c == 'r' && (i == 0 || !is_word_char(chars[i - 1])) {
                let hashes = chars[i + 1..].iter().take_while(|&&x| x == '#').count();
                if chars.get(i + 1 + hashes) == Some(&'"') {
                    toks.push(Tok {
                        kind: Kind::Str,
                        line: l,
                        col: i,
                    });
                    st = State::Raw(hashes);
                    i += 2 + hashes;
                    continue;
                }
            }
            if is_word_char(c) {
                let start = i;
                while i < chars.len() && is_word_char(chars[i]) {
                    i += 1;
                }
                let w: String = chars[start..i].iter().collect();
                toks.push(Tok {
                    kind: Kind::Word(w),
                    line: l,
                    col: start,
                });
                continue;
            }
            let quote = c == '"'
                || (c == '`' && lang.backtick)
                || (c == '\'' && (lang.sq_string || lang.python));
            if quote {
                toks.push(Tok {
                    kind: Kind::Str,
                    line: l,
                    col: i,
                });
                let triple = next == Some(c) && chars.get(i + 2) == Some(&c);
                if triple && c != '`' {
                    st = State::Str(c, 3);
                    i += 3;
                    continue;
                }
                // Find the end on this line; strings left open carry on to the next line
                // only where the language allows it.
                let mut j = i + 1;
                let mut closed = false;
                while j < chars.len() {
                    if chars[j] == '\\' {
                        j += 2;
                        continue;
                    }
                    if chars[j] == c {
                        closed = true;
                        break;
                    }
                    j += 1;
                }
                if closed {
                    i = j + 1;
                } else {
                    let carries = c == '`' || (c == '"' && lang.multiline_strings);
                    if carries {
                        st = State::Str(c, 1);
                    }
                    i = chars.len();
                }
                continue;
            }
            if c == '\'' {
                // A character literal ('a', '\n', '\u{1F600}'), else a lone quote (a
                // lifetime): skipped.
                let lit = if next == Some('\\') {
                    chars[i + 2..]
                        .iter()
                        .take(10)
                        .position(|&x| x == '\'')
                        .map(|p| i + 3 + p)
                } else if chars.get(i + 2) == Some(&'\'') {
                    Some(i + 3)
                } else {
                    None
                };
                match lit {
                    Some(end) => {
                        toks.push(Tok {
                            kind: Kind::Str,
                            line: l,
                            col: i,
                        });
                        i = end;
                    }
                    None => i += 1,
                }
                continue;
            }
            if lang.regex && c == '/' {
                let starts = match toks.last() {
                    None => true,
                    Some(t) => match &t.kind {
                        Kind::Punct(p) => "(,=:[!&|?{};+-*%<>~^".contains(*p),
                        Kind::Word(w) => {
                            matches!(w.as_str(), "return" | "typeof" | "case" | "in" | "of")
                        }
                        Kind::Str => false,
                    },
                };
                if starts {
                    let mut j = i + 1;
                    let mut class = false;
                    let mut end = None;
                    while j < chars.len() {
                        match chars[j] {
                            '\\' => j += 1,
                            '[' => class = true,
                            ']' => class = false,
                            '/' if !class => {
                                end = Some(j);
                                break;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    if let Some(e) = end {
                        toks.push(Tok {
                            kind: Kind::Str,
                            line: l,
                            col: i,
                        });
                        i = e + 1;
                        continue;
                    }
                }
            }
            toks.push(Tok {
                kind: Kind::Punct(c),
                line: l,
                col: i,
            });
            i += 1;
        }
    }
    match st {
        State::Code => Some(toks),
        _ => None,
    }
}

const CASE_WORDS: [&str; 2] = ["case", "default"];
const ACCESS_WORDS: [&str; 3] = ["public", "private", "protected"];
const PY_ENDERS: [&str; 5] = ["return", "pass", "break", "continue", "raise"];

impl<'a> Doc<'a> {
    fn new(lines: &'a [String], line: usize, col: usize, lang: Lang) -> Option<Doc<'a>> {
        let toks = lex(lines, line, col, lang)?;
        let n = toks.len();
        let mut mate = vec![None; n];
        let mut parent = vec![None; n];
        let mut label_colon = vec![false; n];
        let mut line_start = vec![false; n];
        let mut stack: Vec<usize> = vec![];
        // Per enclosing bracket (or the top level): a case label waits for its colon.
        let mut pending: Vec<(Option<usize>, bool)> = vec![];
        let mut prev_line_cont = false;
        let mut last_line: Option<usize> = None;
        for i in 0..n {
            let t = &toks[i];
            parent[i] = stack.last().copied();
            // Python: a logical line starts at the first token of a physical line outside
            // brackets, unless the line before ended with a backslash.
            if last_line != Some(t.line) {
                line_start[i] = stack.is_empty() && !prev_line_cont;
                prev_line_cont = false;
            }
            if t.is('\\') {
                prev_line_cont = true;
            }
            last_line = Some(t.line);
            if t.closer() {
                let want = match t.kind {
                    Kind::Punct(')') => '(',
                    Kind::Punct(']') => '[',
                    _ => '{',
                };
                if let Some(&o) = stack.last()
                    && toks[o].is(want)
                {
                    stack.pop();
                    mate[o] = Some(i);
                    mate[i] = Some(o);
                    parent[i] = stack.last().copied();
                }
            }
            // Labels: `case …:` / `default:` (or `public:`) at the start of a statement.
            let at_start = i == 0 || is_boundary(&toks, &label_colon, i - 1);
            let label = t.word().is_some_and(|w| {
                (lang.case_labels && CASE_WORDS.contains(&w))
                    || (lang.access_labels && ACCESS_WORDS.contains(&w))
            });
            if label && at_start {
                pending.retain(|p| p.0 != parent[i]);
                pending.push((parent[i], true));
            }
            if t.is(':')
                && !toks
                    .get(i + 1)
                    .is_some_and(|x| x.is(':') && x.line == t.line && x.col == t.col + 1)
                && !(i > 0
                    && toks[i - 1].is(':')
                    && toks[i - 1].line == t.line
                    && toks[i - 1].col + 1 == t.col)
                && let Some(p) = pending.iter().position(|p| p.0 == parent[i] && p.1)
            {
                label_colon[i] = true;
                pending.remove(p);
            }
            if t.opener() {
                stack.push(i);
            }
        }
        Some(Doc {
            lines,
            lang,
            toks,
            mate,
            parent,
            label_colon,
            line_start,
        })
    }

    fn indent_of(&self, line: usize) -> String {
        leading(&self.lines[line])
    }

    /// The innermost bracket still open at the end.
    fn open(&self) -> Option<usize> {
        let last = self.toks.len().checked_sub(1)?;
        if self.toks[last].opener() && self.mate[last].is_none() {
            return Some(last);
        }
        let mut p = self.parent[last];
        // A closer's parent is already outside it.
        while let Some(o) = p {
            if self.mate[o].is_none() {
                return Some(o);
            }
            p = self.parent[o];
        }
        None
    }

    /// Whether token `j` ends a statement (read back from the statement after it).
    fn ends_statement(&self, j: usize) -> bool {
        let t = &self.toks[j];
        if is_boundary(&self.toks, &self.label_colon, j) {
            return true;
        }
        // Commas separate the items of a brace block (match arms, enum variants, object
        // members), not of a call's arguments.
        t.is(',') && self.parent[j].is_some_and(|p| self.toks[p].is('{'))
    }

    /// The first token of the statement that token `i` belongs to. Brackets around it
    /// (other than a block's braces) belong to the statement too.
    fn stmt_start(&self, i: usize) -> usize {
        let mut first = i;
        let mut j = i as isize;
        if self.toks[i].closer()
            && let Some(m) = self.mate[i]
        {
            first = m;
            j = m as isize;
        }
        j -= 1;
        while j >= 0 {
            let k = j as usize;
            let t = &self.toks[k];
            if t.is('}') || self.ends_statement(k) {
                break;
            }
            if t.closer() {
                match self.mate[k] {
                    Some(m) => {
                        first = m;
                        j = m as isize - 1;
                        continue;
                    }
                    None => {
                        first = k;
                    }
                }
            } else if t.opener() {
                // An enclosing bracket: a block's brace starts statements; a parenthesis
                // or bracket is part of the statement around it.
                if t.is('{') {
                    break;
                }
                first = k;
            } else {
                first = k;
            }
            j -= 1;
        }
        first
    }

    /// The line a bracket's statement starts on: what its contents indent from and its
    /// closer lines up with.
    fn anchor(&self, o: usize) -> usize {
        self.toks[self.stmt_start(o)].line
    }

    /// The statement `s..=e` ends with a braceless header: the line of its keyword.
    fn header(&self, s: usize, e: usize) -> Option<usize> {
        if !self.lang.headers {
            return None;
        }
        let t = &self.toks[e];
        if matches!(t.word(), Some("else" | "do")) {
            return Some(t.line);
        }
        if t.is(')')
            && let Some(m) = self.mate[e]
            && m > s
            && let Some(w) = self.toks[m - 1].word()
            && matches!(
                w,
                "if" | "for" | "while" | "foreach" | "using" | "lock" | "fixed"
            )
        {
            return Some(self.toks[m - 1].line);
        }
        None
    }

    /// Token `e` is an operator that continues its expression on the next line.
    fn continues(&self, e: usize) -> bool {
        let Kind::Punct(c) = self.toks[e].kind else {
            return false;
        };
        let before = (e > 0)
            .then(|| &self.toks[e - 1])
            .filter(|p| p.line == self.toks[e].line && p.col + 1 == self.toks[e].col)
            .and_then(|p| match p.kind {
                Kind::Punct(q) => Some(q),
                _ => None,
            });
        match c {
            '=' | '/' | '%' => true,
            '>' => matches!(before, Some('=' | '-')),
            '&' => before == Some('&'),
            '|' => before == Some('|'),
            '+' => before != Some('+'),
            '-' => before != Some('-'),
            '*' => before != Some('.'),
            _ => false,
        }
    }

    /// Indentation for a new line after the end of the text (brace languages).
    fn enter_braces(&self, unit: &str) -> Option<String> {
        let last = self.toks.len().checked_sub(1)?;
        let open = self.open();
        if let Some(o) = open
            && (!self.toks[o].is('{') || o == last)
        {
            return Some(self.indent_of(self.anchor(o)) + unit);
        }
        let t = &self.toks[last];
        // After a closed block: the level of the statement it belongs to.
        if t.is('}') {
            return Some(self.indent_of(self.toks[self.stmt_start(last)].line));
        }
        if self.label_colon[last] {
            let s = if last > 0 {
                self.stmt_start(last - 1)
            } else {
                last
            };
            return Some(self.indent_of(self.toks[s].line) + unit);
        }
        if t.is(';') || self.ends_statement(last) {
            if last == 0 {
                return Some(self.indent_of(t.line));
            }
            let prev = last - 1;
            if self.toks[prev].opener() && self.mate[prev].is_none() {
                return Some(self.indent_of(self.anchor(prev)) + unit);
            }
            return Some(self.indent_of(self.toks[self.stmt_start(prev)].line));
        }
        let s = self.stmt_start(last);
        if let Some(h) = self.header(s, last) {
            return Some(self.indent_of(h) + unit);
        }
        let base = self.indent_of(self.toks[s].line);
        if self.continues(last) {
            return Some(base + unit);
        }
        // A statement continued on a line that starts with an operator or `.` (a method
        // chain): the next line continues at that line's level.
        let l = self.toks[last].line;
        if l != self.toks[s].line
            && let Some(f) = (s..=last).find(|&j| self.toks[j].line == l)
            && matches!(self.toks[f].kind, Kind::Punct(p) if !matches!(p, ')' | ']' | '}'))
        {
            return Some(self.indent_of(l));
        }
        Some(base)
    }

    /// Python: the first token of the logical line holding token `i`.
    fn logical_start(&self, i: usize) -> usize {
        (0..=i).rev().find(|&j| self.line_start[j]).unwrap_or(0)
    }

    fn enter_python(&self, unit: &str) -> Option<String> {
        let last = self.toks.len().checked_sub(1)?;
        if let Some(o) = self.open() {
            return Some(self.indent_of(self.toks[self.logical_start(o)].line) + unit);
        }
        let s = self.logical_start(last);
        let base = self.indent_of(self.toks[s].line);
        let t = &self.toks[last];
        if t.is(':') || t.is('\\') {
            return Some(base + unit);
        }
        if self.toks[s].word().is_some_and(|w| PY_ENDERS.contains(&w)) {
            return Some(dedent(&base, unit));
        }
        Some(base)
    }
}

fn is_boundary(toks: &[Tok], label_colon: &[bool], j: usize) -> bool {
    let t = &toks[j];
    t.is(';') || t.is('{') || t.is('}') || label_colon.get(j).copied().unwrap_or(false)
}

/// The leading whitespace of a line.
pub fn leading(s: &str) -> String {
    s.chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

/// One level less than `indent`.
fn dedent(indent: &str, unit: &str) -> String {
    if let Some(s) = indent.strip_suffix(unit) {
        return s.to_string();
    }
    if let Some(s) = indent.strip_suffix('\t') {
        return s.to_string();
    }
    let spaces = indent
        .chars()
        .rev()
        .take_while(|c| *c == ' ')
        .count()
        .min(unit.len().max(1));
    indent[..indent.len() - spaces].to_string()
}

fn width(s: &str, tab: usize) -> usize {
    s.chars().map(|c| if c == '\t' { tab } else { 1 }).sum()
}

/// The indentation for a new line that Enter starts at (`line`, `col`), or None to use
/// the plain rule.
pub fn enter(lines: &[String], line: usize, col: usize, lang: Lang, unit: &str) -> Option<String> {
    // Inside a comment or string: the line's own indentation.
    let Some(doc) = Doc::new(lines, line, col, lang) else {
        return Some(leading(&lines[line]));
    };
    if lang.python {
        doc.enter_python(unit)
    } else {
        doc.enter_braces(unit)
    }
}

/// The indentation for a line that starts with a closing bracket (the caret at
/// (`line`, `col`) just before it): the indentation of the line its opener's statement
/// starts on.
pub fn closing(lines: &[String], line: usize, col: usize, lang: Lang) -> Option<String> {
    let doc = Doc::new(lines, line, col, lang)?;
    let o = doc.open()?;
    Some(if lang.python {
        doc.indent_of(doc.toks[doc.logical_start(o)].line)
    } else {
        doc.indent_of(doc.anchor(o))
    })
}

/// After typing `c` at (`line`, `col`) (the caret now just after it): the indentation its
/// line should have instead, if it should move.
pub fn typed(
    lines: &[String],
    line: usize,
    col: usize,
    c: char,
    lang: Lang,
    unit: &str,
    tab: usize,
) -> Option<String> {
    let text = lines.get(line)?;
    let ind = leading(text);
    let before: String = text.chars().take(col.saturating_sub(1)).collect();
    let first_on_line = before.trim().is_empty();
    let want = if lang.python {
        if c != ':' {
            return None;
        }
        python_label(lines, line, tab)?
    } else {
        match c {
            ')' | ']' | '}' if first_on_line => closing(lines, line, char_len(&ind), lang)?,
            '{' if first_on_line => brace_line(lines, line, lang)?,
            ':' if lang.case_labels => {
                let ends = text.trim_end().ends_with(':') && !text.trim_end().ends_with("::");
                if !ends || char_len(text) != col {
                    return None;
                }
                case_line(lines, line, lang, unit)?
            }
            _ => return None,
        }
    };
    (want != ind).then_some(want)
}

/// A line starting with `{` (a block's brace on its own line): the level of the
/// statement above it, which the block belongs to. None when the line above ends a
/// statement (a block of its own) or the brace is inside brackets.
fn brace_line(lines: &[String], line: usize, lang: Lang) -> Option<String> {
    let doc = Doc::new(lines, line, char_len(&leading(&lines[line])), lang)?;
    let last = doc.toks.len().checked_sub(1)?;
    if doc.open().is_some_and(|o| !doc.toks[o].is('{'))
        || doc.ends_statement(last)
        || doc.toks[last].is(';')
    {
        return None;
    }
    let s = doc.stmt_start(last);
    let l = doc.header(s, last).unwrap_or(doc.toks[s].line);
    Some(doc.indent_of(l))
}

/// A line starting with `case` or `default`: the level of the other cases in its switch
/// (the first one: one level in from the switch, or at its level in Go and Swift).
fn case_line(lines: &[String], line: usize, lang: Lang, unit: &str) -> Option<String> {
    let text = &lines[line];
    let word: String = text
        .trim_start()
        .chars()
        .take_while(|c| is_word_char(*c))
        .collect();
    if !lang.case_labels || !CASE_WORDS.contains(&word.as_str()) {
        return None;
    }
    let doc = Doc::new(lines, line, char_len(&leading(text)), lang)?;
    let o = doc.open().filter(|&o| doc.toks[o].is('{'))?;
    let prev_case = (o + 1..doc.toks.len())
        .rev()
        .find(|&j| doc.label_colon[j] && doc.parent[j] == Some(o));
    Some(match prev_case {
        Some(j) => doc.indent_of(doc.toks[doc.stmt_start(j - 1)].line),
        None if lang.flat_cases => doc.indent_of(doc.anchor(o)),
        None => doc.indent_of(doc.anchor(o)) + unit,
    })
}

/// The indentation line `line` belongs at, from the text above it: what Enter at the end
/// of the line above gives, or for a line starting with a closing bracket, `{`, or a
/// `case` label, where typing it would put it. None for Python (where a line after a
/// block may belong in it or after it: only the writer knows) and when it can't tell.
pub fn line_target(lines: &[String], line: usize, lang: Lang, unit: &str) -> Option<String> {
    if lang.python {
        return None;
    }
    let text = lines.get(line)?;
    let ind = char_len(&leading(text));
    let first = text.trim_start().chars().next();
    if matches!(first, Some('}' | ')' | ']')) {
        return closing(lines, line, ind, lang);
    }
    if first == Some('{')
        && let Some(t) = brace_line(lines, line, lang)
    {
        return Some(t);
    }
    if let Some(t) = case_line(lines, line, lang, unit) {
        return Some(t);
    }
    match line.checked_sub(1) {
        None => Some(String::new()),
        Some(p) => enter(lines, p, char_len(&lines[p]), lang, unit),
    }
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Python: a line just finished as `else:`, `elif …:`, `except …:` or `finally:` lines up
/// with the `if`/`for`/`while`/`try` it belongs to (the nearest one less indented above).
fn python_label(lines: &[String], line: usize, tab: usize) -> Option<String> {
    let text = lines[line].trim();
    let word: String = text.chars().take_while(|c| is_word_char(*c)).collect();
    let owners: &[&str] = match word.as_str() {
        "else" => &["if", "elif", "for", "while", "try", "except"],
        "elif" => &["if", "elif"],
        "except" => &["try", "except"],
        "finally" => &["try", "except", "else"],
        _ => return None,
    };
    if !text.ends_with(':') {
        return None;
    }
    let mut min = width(&leading(&lines[line]), tab);
    for l in (0..line).rev() {
        let t = lines[l].trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let ind = leading(&lines[l]);
        let w = width(&ind, tab);
        if w >= min {
            continue;
        }
        let first: String = t.chars().take_while(|c| is_word_char(*c)).collect();
        if owners.contains(&first.as_str()) {
            return Some(ind);
        }
        min = w;
        if w == 0 {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::editor::{Buffer, Pos};
    use crate::highlight::HlCache;

    /// `text` with `|` at the caret, in a file of `lang` indented by 4 spaces; then `keys`
    /// (`\n` is Enter, anything else is typed). The text after, `|` at the caret.
    fn run(lang: &str, text: &str, keys: &str) -> String {
        // The last `|` (the text may hold `||`).
        let at = text.rfind('|').expect("a caret");
        let raw = format!("{}{}", &text[..at], &text[at + 1..]);
        let mut b = Buffer::from_text(1, None, &raw, HlCache::new("Plain Text".into()));
        b.lang = Some(lang.into());
        b.indent_unit = "    ".into();
        b.tab_size = 4;
        let before = &raw[..at];
        let line = before.matches('\n').count();
        let col = before.rsplit('\n').next().unwrap().chars().count();
        b.goto(Pos::new(line, col));
        for c in keys.chars() {
            if c == '\n' {
                b.newline(true);
            } else {
                b.insert_char(c);
            }
        }
        let mut lines = b.lines.clone();
        let l = &mut lines[b.cursor.line];
        let byte = l
            .char_indices()
            .nth(b.cursor.col)
            .map_or(l.len(), |(i, _)| i);
        l.insert(byte, '|');
        lines.join("\n")
    }

    /// Enter once.
    fn enter(lang: &str, text: &str) -> String {
        run(lang, text, "\n")
    }

    // ---------- braceless bodies (C family) ----------

    #[test]
    fn braceless_if_body_indents_then_goes_back_out() {
        for lang in [
            "java",
            "c",
            "cpp",
            "csharp",
            "javascript",
            "typescript",
            "tsx",
            "php",
            "dart",
            "kotlin",
            "scala",
            "groovy",
            "zig",
        ] {
            assert_eq!(
                run(lang, "if (a)|", "\nx();\n"),
                "if (a)\n    x();\n|",
                "{lang}"
            );
        }
    }

    #[test]
    fn braceless_body_inside_a_method() {
        let text = "class A {\n    void f() {\n        if (a)|";
        assert_eq!(
            run("java", text, "\nx();\ny();"),
            "class A {\n    void f() {\n        if (a)\n            x();\n        y();|"
        );
    }

    #[test]
    fn nested_braceless_bodies_go_back_to_the_outermost() {
        assert_eq!(
            enter("java", "if (a)\n    if (b)\n        x();|"),
            "if (a)\n    if (b)\n        x();\n|"
        );
        assert_eq!(
            run("c", "    if (a)|", "\nif (b)\nx();\n"),
            "    if (a)\n        if (b)\n            x();\n    |"
        );
    }

    #[test]
    fn every_braceless_header() {
        for h in [
            "for (int i = 0; i < n; i++)",
            "while (x > 0)",
            "else",
            "do",
            "else if (b)",
            "} else",
            "foreach (var a in b)",
            "using (var f = open())",
            "lock (o)",
        ] {
            let text = format!("    {h}|");
            assert_eq!(enter("csharp", &text), format!("    {h}\n        |"), "{h}");
        }
    }

    #[test]
    fn else_after_a_braceless_body() {
        assert_eq!(
            run("java", "if (a)\n    x();\nelse|", "\ny();\n"),
            "if (a)\n    x();\nelse\n    y();\n|"
        );
    }

    #[test]
    fn body_on_the_headers_line() {
        assert_eq!(
            enter("java", "    if (a) return;|"),
            "    if (a) return;\n    |"
        );
        // Kotlin and JavaScript without semicolons.
        assert_eq!(
            enter("kotlin", "if (a)\n    foo()|"),
            "if (a)\n    foo()\n|"
        );
        assert_eq!(enter("javascript", "if (a) foo()|"), "if (a) foo()\n|");
    }

    #[test]
    fn languages_without_braceless_bodies_keep_the_level() {
        assert_eq!(enter("rust", "    if (a)|"), "    if (a)\n    |");
        assert_eq!(enter("go", "    if (a)|"), "    if (a)\n    |");
    }

    #[test]
    fn a_brace_on_its_own_line_lines_up_with_its_header() {
        assert_eq!(run("java", "    if (a)|", "\n{"), "    if (a)\n    {|}");
        assert_eq!(run("c", "void f()|", "\n{"), "void f()\n{|}");
        assert_eq!(run("c", "void f()|", "\n{\n"), "void f()\n{\n    |\n}");
    }

    // ---------- blocks and brackets ----------

    #[test]
    fn enter_between_braces_opens_the_block() {
        for lang in ["java", "rust", "go", "javascript", "css", "json", "swift"] {
            assert_eq!(
                enter(lang, "    x {|}"),
                "    x {\n        |\n    }",
                "{lang}"
            );
        }
        assert_eq!(enter("rust", "    foo(|)"), "    foo(\n        |\n    )");
    }

    #[test]
    fn after_a_block_back_to_its_statement() {
        assert_eq!(
            enter("java", "    if (a) {\n        x();\n    }|"),
            "    if (a) {\n        x();\n    }\n    |"
        );
        assert_eq!(
            enter("rust", "fn f() {\n    let v = vec![\n        1,\n    ];|"),
            "fn f() {\n    let v = vec![\n        1,\n    ];\n    |"
        );
    }

    #[test]
    fn statements_keep_the_blocks_level() {
        assert_eq!(
            enter("java", "void f() {\n    x();|"),
            "void f() {\n    x();\n    |"
        );
        assert_eq!(enter("java", "void f() {|"), "void f() {\n    |");
        // The block's own level, even when it isn't one unit in.
        assert_eq!(
            enter("java", "void f() {\n  x();|"),
            "void f() {\n  x();\n  |"
        );
    }

    #[test]
    fn multi_line_call_arguments() {
        assert_eq!(
            run("java", "    foo(a,|", "\nb);\n"),
            "    foo(a,\n        b);\n    |"
        );
        assert_eq!(
            run("rust", "    foo(|", "\na,\n"),
            "    foo(\n        a,\n        |"
        );
        assert_eq!(
            enter("python", "x = foo(a,\n    b)|"),
            "x = foo(a,\n    b)\n|"
        );
    }

    #[test]
    fn multi_line_condition_before_a_block() {
        assert_eq!(
            enter("java", "    if (a &&\n            b) {|"),
            "    if (a &&\n            b) {\n        |"
        );
        assert_eq!(
            run(
                "java",
                "    if (a &&\n            b) {\n        x();|",
                "\n}"
            ),
            "    if (a &&\n            b) {\n        x();\n    }|"
        );
    }

    #[test]
    fn closing_brackets_line_up_as_typed() {
        assert_eq!(
            run("java", "void f() {\n    x();\n    |", "}"),
            "void f() {\n    x();\n}|"
        );
        assert_eq!(
            run("rust", "    foo(\n        a,\n        |", ")"),
            "    foo(\n        a,\n    )|"
        );
        assert_eq!(
            run("json", "{\n    \"a\": [\n        1\n        |", "]"),
            "{\n    \"a\": [\n        1\n    ]|"
        );
        // Not first on the line: left alone.
        assert_eq!(
            run("java", "void f() {\n    x(|", ")"),
            "void f() {\n    x()|"
        );
    }

    #[test]
    fn enter_before_a_closing_brace() {
        assert_eq!(
            enter("java", "void f() {\n    x();|}"),
            "void f() {\n    x();\n|}"
        );
    }

    #[test]
    fn lambda_and_callback_bodies() {
        assert_eq!(
            enter("java", "    list.forEach(x -> {|"),
            "    list.forEach(x -> {\n        |"
        );
        assert_eq!(
            run("javascript", "foo(function () {\n    bar();\n|", "}"),
            "foo(function () {\n    bar();\n}|"
        );
        assert_eq!(
            enter("javascript", "foo(function () {\n    bar();\n});|"),
            "foo(function () {\n    bar();\n});\n|"
        );
    }

    #[test]
    fn object_literals_and_match_arms() {
        assert_eq!(
            run("javascript", "const o = {|", "\na: 1,\n"),
            "const o = {\n    a: 1,\n    |"
        );
        assert_eq!(
            enter("rust", "match x {\n    A => {\n    }\n    B =>|"),
            "match x {\n    A => {\n    }\n    B =>\n        |"
        );
        assert_eq!(
            enter("rust", "match x {\n    B => foo(),|"),
            "match x {\n    B => foo(),\n    |"
        );
        assert_eq!(
            enter("rust", "enum E {\n    A,|"),
            "enum E {\n    A,\n    |"
        );
    }

    // ---------- continued statements ----------

    #[test]
    fn a_trailing_operator_continues_the_statement() {
        for (lang, line) in [
            ("java", "int x = a +"),
            ("java", "boolean b = c &&"),
            ("javascript", "const f = (x) =>"),
            ("javascript", "let y ="),
            ("rust", "fn f() ->"),
            ("kotlin", "fun f() ="),
            ("c", "x = y ||"),
        ] {
            let text = format!("    {line}|");
            assert_eq!(
                enter(lang, &text),
                format!("    {line}\n        |"),
                "{line}"
            );
        }
        assert_eq!(
            run("java", "    int x = a +|", "\nb;\n"),
            "    int x = a +\n        b;\n    |"
        );
    }

    #[test]
    fn not_continuations() {
        for line in ["i++;", "i--", "import a.*"] {
            let text = format!("    {line}|");
            assert_eq!(
                enter("kotlin", &text),
                format!("    {line}\n    |"),
                "{line}"
            );
        }
    }

    #[test]
    fn method_chains_keep_their_level() {
        assert_eq!(
            enter("rust", "    let v = x\n        .iter()|"),
            "    let v = x\n        .iter()\n        |"
        );
        assert_eq!(
            enter("rust", "    let v = x\n        .iter()\n        .count();|"),
            "    let v = x\n        .iter()\n        .count();\n    |"
        );
    }

    // ---------- switch / case ----------

    #[test]
    fn case_labels() {
        let text = "switch (x) {\n    case 1:|";
        assert_eq!(
            run("java", text, "\nfoo();\nbreak;\ncase 2:"),
            "switch (x) {\n    case 1:\n        foo();\n        break;\n    case 2:|"
        );
        assert_eq!(
            run("javascript", text, "\nbreak;\ndefault:\n"),
            "switch (x) {\n    case 1:\n        break;\n    default:\n        |"
        );
        // The first case, typed after the switch's brace.
        assert_eq!(
            run("c", "switch (x) {|", "\ncase 1:"),
            "switch (x) {\n    case 1:|"
        );
    }

    #[test]
    fn flat_cases_in_go_and_swift() {
        for lang in ["go", "swift"] {
            assert_eq!(
                run(lang, "switch x {|", "\ncase 1:\nfoo()\ncase 2:"),
                "switch x {\ncase 1:\n    foo()\ncase 2:|",
                "{lang}"
            );
        }
    }

    #[test]
    fn cpp_access_labels() {
        assert_eq!(
            enter("cpp", "class A {\npublic:|"),
            "class A {\npublic:\n    |"
        );
    }

    #[test]
    fn scope_colons_are_not_labels() {
        assert_eq!(
            enter("cpp", "void f() {\n    std::cout << x;|"),
            "void f() {\n    std::cout << x;\n    |"
        );
    }

    // ---------- what isn't code ----------

    #[test]
    fn brackets_in_strings_and_comments_dont_count() {
        assert_eq!(enter("java", "String s = \"(\";|"), "String s = \"(\";\n|");
        assert_eq!(enter("java", "x(); // (|"), "x(); // (\n|");
        assert_eq!(enter("java", "if (a) // check|"), "if (a) // check\n    |");
        assert_eq!(enter("java", "x(); /* { */|"), "x(); /* { */\n|");
        assert_eq!(enter("c", "char c = '{';|"), "char c = '{';\n|");
        assert_eq!(
            enter("javascript", "const s = `${a} {`;|"),
            "const s = `${a} {`;\n|"
        );
        assert_eq!(
            enter("javascript", "const r = /[(]/;|"),
            "const r = /[(]/;\n|"
        );
        assert_eq!(enter("rust", "let s = r#\"{\"#;|"), "let s = r#\"{\"#;\n|");
        assert_eq!(enter("php", "<?php\nx(); # (|"), "<?php\nx(); # (\n|");
    }

    #[test]
    fn rust_lifetimes_are_not_quotes() {
        assert_eq!(
            enter("rust", "fn f<'a>(x: &'a str) -> &'a str {|"),
            "fn f<'a>(x: &'a str) -> &'a str {\n    |"
        );
    }

    #[test]
    fn c_preprocessor_lines_are_skipped() {
        assert_eq!(
            enter("c", "#include <stdio.h>\n#define X (\nint main() {|"),
            "#include <stdio.h>\n#define X (\nint main() {\n    |"
        );
    }

    #[test]
    fn css_urls_are_not_comments() {
        assert_eq!(
            enter("css", "a {\n    background: url(http://x/y.png);|"),
            "a {\n    background: url(http://x/y.png);\n    |"
        );
        assert_eq!(
            run("css", "a {|", "\ncolor: red;\n}"),
            "a {\n    color: red;\n}|"
        );
    }

    #[test]
    fn inside_a_block_comment_or_string_the_line_keeps_its_indentation() {
        assert_eq!(
            enter("java", "    /* a long\n       comment|"),
            "    /* a long\n       comment\n       |"
        );
        assert_eq!(
            enter("javascript", "const s = `\n  line|"),
            "const s = `\n  line\n  |"
        );
    }

    // ---------- Enter in the middle of a line ----------

    #[test]
    fn enter_mid_line_moves_the_rest_to_the_right_level() {
        assert_eq!(enter("java", "if (a) |x();"), "if (a)\n    |x();");
        assert_eq!(enter("java", "    foo(a, |b);"), "    foo(a,\n        |b);");
    }

    #[test]
    fn enter_in_the_indentation_keeps_the_plain_behavior() {
        assert_eq!(enter("java", "    |x();"), "    \n    |x();");
        assert_eq!(enter("java", "|x();"), "\n|x();");
    }

    // ---------- Python ----------

    #[test]
    fn python_blocks() {
        assert_eq!(enter("python", "def f():|"), "def f():\n    |");
        assert_eq!(
            enter("python", "def f():\n    return 1|"),
            "def f():\n    return 1\n|"
        );
        for w in ["pass", "break", "continue", "raise ValueError()", "return"] {
            let text = format!("for x in y:\n    if x:\n        {w}|");
            assert_eq!(
                enter("python", &text),
                format!("for x in y:\n    if x:\n        {w}\n    |"),
                "{w}"
            );
        }
        assert_eq!(
            enter("python", "if a:\n    x = 1|"),
            "if a:\n    x = 1\n    |"
        );
        assert_eq!(enter("starlark", "def f():|"), "def f():\n    |");
    }

    #[test]
    fn python_brackets_and_continuations() {
        assert_eq!(
            run("python", "x = foo(a,|", "\nb)\n"),
            "x = foo(a,\n    b)\n|"
        );
        assert_eq!(enter("python", "x = [|"), "x = [\n    |");
        assert_eq!(
            enter("python", "    x = 1 + \\|"),
            "    x = 1 + \\\n        |"
        );
        assert_eq!(
            enter("python", "if (a and\n        b):|"),
            "if (a and\n        b):\n    |"
        );
    }

    #[test]
    fn python_colons_in_strings_and_comments() {
        assert_eq!(enter("python", "x = 1  # note:|"), "x = 1  # note:\n|");
        assert_eq!(enter("python", "s = \"a:\"|"), "s = \"a:\"\n|");
        assert_eq!(enter("python", "d = {'a': 1}|"), "d = {'a': 1}\n|");
        // Inside a triple-quoted string: the line's own indentation.
        assert_eq!(enter("python", "s = \"\"\"abc:|"), "s = \"\"\"abc:\n|");
        assert_eq!(
            enter("python", "    s = \"\"\"abc:|"),
            "    s = \"\"\"abc:\n    |"
        );
    }

    #[test]
    fn python_else_elif_except_finally_line_up() {
        assert_eq!(
            run("python", "if a:\n    x = 1\n    else|", ":"),
            "if a:\n    x = 1\nelse:|"
        );
        assert_eq!(
            run("python", "if a:\n    x = 1\n    elif b|", ":"),
            "if a:\n    x = 1\nelif b:|"
        );
        assert_eq!(
            run(
                "python",
                "def f():\n    try:\n        x()\n        except ValueError|",
                ":"
            ),
            "def f():\n    try:\n        x()\n    except ValueError:|"
        );
        assert_eq!(
            run(
                "python",
                "try:\n    x()\nexcept E:\n    y()\n    finally|",
                ":"
            ),
            "try:\n    x()\nexcept E:\n    y()\nfinally:|"
        );
        // Already in place: unchanged.
        assert_eq!(
            run("python", "if a:\n    x = 1\nelse|", ":"),
            "if a:\n    x = 1\nelse:|"
        );
        // A dict's colon isn't a label.
        assert_eq!(run("python", "    else_ = {1|", ":"), "    else_ = {1:|");
    }

    // ---------- the rest ----------

    #[test]
    fn other_languages_keep_the_plain_behavior() {
        assert_eq!(enter("ruby", "  if a|"), "  if a\n  |");
        assert_eq!(enter("markdown", "  - item|"), "  - item\n  |");
    }

    #[test]
    fn off_keeps_the_plain_behavior() {
        let mut b = Buffer::from_text(1, None, "if (a)", HlCache::new("Plain Text".into()));
        b.lang = Some("java".into());
        b.smart_indent = false;
        b.goto(Pos::new(0, 6));
        b.newline(true);
        assert_eq!(b.text(), "if (a)\n");
        b.insert_text("    x();");
        b.newline(true);
        b.insert_char('}');
        assert_eq!(b.text(), "if (a)\n    x();\n    }");
    }

    #[test]
    fn enter_and_a_typed_brace_are_one_undo_step_each() {
        let mut b = Buffer::from_text(
            1,
            None,
            "void f() {\n    x();",
            HlCache::new("Plain Text".into()),
        );
        b.lang = Some("java".into());
        b.indent_unit = "    ".into();
        b.goto(Pos::new(1, 8));
        b.newline(true);
        b.insert_char('}');
        assert_eq!(b.text(), "void f() {\n    x();\n}");
        b.undo();
        assert_eq!(b.text(), "void f() {\n    x();\n    ");
        b.undo();
        assert_eq!(b.text(), "void f() {\n    x();");
    }

    #[test]
    fn tabs() {
        let mut b = Buffer::from_text(1, None, "\tif (a)", HlCache::new("Plain Text".into()));
        b.lang = Some("c".into());
        b.indent_unit = "\t".into();
        b.goto(Pos::new(0, 7));
        b.newline(true);
        b.insert_text("x();");
        b.newline(true);
        assert_eq!(b.text(), "\tif (a)\n\t\tx();\n\t");
    }
}

#[cfg(test)]
mod more_tests {
    use crate::editor::{Buffer, Pos};
    use crate::highlight::HlCache;

    fn buffer(lang: &str, text: &str, at: Pos) -> Buffer {
        let mut b = Buffer::from_text(1, None, text, HlCache::new("Plain Text".into()));
        b.lang = Some(lang.into());
        b.indent_unit = "    ".into();
        b.goto(at);
        b
    }

    /// LakeScript reads like the C family: braceless `if (…)` bodies, `$variables`,
    /// `'…'` strings.
    #[test]
    fn lakescript() {
        let mut b = buffer(
            "lakescript",
            "void add(string $name) {\n    if (!$errors.has($name))",
            Pos::new(1, 28),
        );
        b.newline(true);
        b.insert_text("$errors[$name] = [];");
        b.newline(true);
        assert_eq!(
            b.text(),
            "void add(string $name) {\n    if (!$errors.has($name))\n        $errors[$name] = [];\n    "
        );
        let mut b = buffer("lakescript", "    $s = '(';", Pos::new(0, 13));
        b.newline(true);
        assert_eq!(b.text(), "    $s = '(';\n    ");
    }

    /// Insert Line After (Cmd+Enter) anywhere on a line indents like Enter at its end: a
    /// signature's body, a braceless `if`'s statement, back out after one. Insert Line
    /// Before like Enter at the end of the line above.
    #[test]
    fn insert_line_after_and_before() {
        let mut b = buffer("java", "    void f() {\n    }", Pos::new(0, 6));
        b.insert_line_after(false);
        assert_eq!(b.text(), "    void f() {\n        \n    }");
        assert_eq!(b.cursor, Pos::new(1, 8));
        let mut b = buffer("lakescript", "if ($a)\n    x();", Pos::new(0, 2));
        b.insert_line_after(false);
        assert_eq!(b.text(), "if ($a)\n    \n    x();");
        let mut b = buffer("lakescript", "if ($a)\n    x();", Pos::new(1, 2));
        b.insert_line_after(false);
        assert_eq!(b.text(), "if ($a)\n    x();\n");
        let mut b = buffer("python", "def f():\n    return 1", Pos::new(1, 0));
        b.insert_line_after(true);
        assert_eq!(b.text(), "def f():\n    \n    return 1");
        let mut b = buffer("java", "x();", Pos::new(0, 0));
        b.insert_line_after(true);
        assert_eq!(b.text(), "\nx();");
        // Off: the line's own indentation.
        let mut b = buffer("java", "    void f() {", Pos::new(0, 0));
        b.smart_indent = false;
        b.insert_line_after(false);
        assert_eq!(b.text(), "    void f() {\n    ");
    }
}

#[cfg(test)]
mod tab_tests {
    use crate::editor::{Buffer, Pos};
    use crate::highlight::HlCache;

    /// `text` with `|` at the caret, in `lang`; Tab pressed `n` times. The text after, `|`
    /// at the caret.
    fn tab(lang: &str, text: &str, n: usize) -> String {
        let at = text.rfind('|').unwrap();
        let raw = format!("{}{}", &text[..at], &text[at + 1..]);
        let mut b = Buffer::from_text(1, None, &raw, HlCache::new("Plain Text".into()));
        b.lang = Some(lang.into());
        b.indent_unit = "    ".into();
        b.tab_size = 4;
        let before = &raw[..at];
        b.goto(Pos::new(
            before.matches('\n').count(),
            before.rsplit('\n').next().unwrap().chars().count(),
        ));
        for _ in 0..n {
            b.insert_indent();
        }
        let mut lines = b.lines.clone();
        let l = &mut lines[b.cursor.line];
        let byte = l
            .char_indices()
            .nth(b.cursor.col)
            .map_or(l.len(), |(i, _)| i);
        l.insert(byte, '|');
        lines.join("\n")
    }

    #[test]
    fn tab_on_an_empty_line_goes_to_its_level() {
        let text = "class A {\n    void f() {\n        x();\n|";
        assert_eq!(
            tab("java", text, 1),
            "class A {\n    void f() {\n        x();\n        |"
        );
        // A second Tab adds a level as usual.
        assert_eq!(
            tab("java", text, 2),
            "class A {\n    void f() {\n        x();\n            |"
        );
        assert_eq!(tab("lakescript", "if ($a)\n|", 1), "if ($a)\n    |");
        assert_eq!(
            tab("rust", "fn f() {\n    let x = 1;\n  |", 1),
            "fn f() {\n    let x = 1;\n    |"
        );
    }

    #[test]
    fn tab_before_a_lines_text_moves_the_whole_line() {
        assert_eq!(tab("java", "void f() {\n|x();", 1), "void f() {\n    |x();");
        assert_eq!(
            tab("java", "void f() {\n | x();", 1),
            "void f() {\n    |x();"
        );
        // A closing brace, a brace on its own line and a case label go where typing them
        // would.
        assert_eq!(
            tab("java", "void f() {\n    if (a) {\n        x();\n|}", 1),
            "void f() {\n    if (a) {\n        x();\n    |}"
        );
        assert_eq!(tab("c", "    if (a)\n|{", 1), "    if (a)\n    |{");
        assert_eq!(
            tab(
                "java",
                "    switch (x) {\n        case 1:\n            break;\n|case 2:",
                1
            ),
            "    switch (x) {\n        case 1:\n            break;\n        |case 2:"
        );
    }

    #[test]
    fn tab_at_or_past_the_level_indents_one_more() {
        assert_eq!(
            tab("java", "void f() {\n    |x();", 1),
            "void f() {\n        |x();"
        );
        assert_eq!(
            tab("java", "void f() {\n        |", 1),
            "void f() {\n            |"
        );
        // After text: a level of spaces at the caret, as always.
        assert_eq!(
            tab("java", "void f() {\n    x();|", 1),
            "void f() {\n    x();    |"
        );
    }

    #[test]
    fn python_and_other_languages_keep_the_plain_tab() {
        assert_eq!(
            tab("python", "def f():\n    x = 1\n|", 1),
            "def f():\n    x = 1\n    |"
        );
        assert_eq!(
            tab("python", "def f():\n    if a:\n        x = 1\n|", 1),
            "def f():\n    if a:\n        x = 1\n    |"
        );
        assert_eq!(tab("ruby", "def f\n  if a\n|", 1), "def f\n  if a\n    |");
    }

    #[test]
    fn tab_jump_is_one_undo_step() {
        let mut b = Buffer::from_text(
            1,
            None,
            "void f() {\n    if (a) {\n",
            HlCache::new("Plain Text".into()),
        );
        b.lang = Some("java".into());
        b.indent_unit = "    ".into();
        b.goto(Pos::new(2, 0));
        b.insert_indent();
        assert_eq!(b.lines[2], "        ");
        b.undo();
        assert_eq!(b.lines[2], "");
    }
}

#[cfg(test)]
mod blank_line_tests {
    use crate::editor::{Buffer, Pos};
    use crate::highlight::HlCache;

    fn buffer(lang: &str, text: &str, at: Pos) -> Buffer {
        let mut b = Buffer::from_text(1, None, text, HlCache::new("Plain Text".into()));
        b.lang = Some(lang.into());
        b.indent_unit = "    ".into();
        b.tab_size = 4;
        b.goto(at);
        b
    }

    /// Enter twice empties the first blank line (no trailing spaces); going back up to
    /// it and typing puts the text at the block's level, not at column 0.
    #[test]
    fn typing_on_an_emptied_line_indents_it() {
        let mut b = buffer("java", "void f() {\n    x();\n}", Pos::new(1, 8));
        b.newline(true);
        b.newline(true);
        assert_eq!(b.text(), "void f() {\n    x();\n\n    \n}");
        b.goto(Pos::new(2, 0));
        b.insert_char('y');
        assert_eq!(b.lines[2], "    y");
        assert_eq!(b.cursor, Pos::new(2, 5));
        b.undo();
        assert_eq!(b.lines[2], "", "one undo step with the keystroke");
    }

    #[test]
    fn enter_on_an_emptied_line_starts_the_next_at_the_level() {
        let mut b = buffer("lakescript", "void f() {\n    x();\n\n}", Pos::new(2, 0));
        b.newline(true);
        assert_eq!(b.text(), "void f() {\n    x();\n\n    \n}");
        assert_eq!(b.cursor, Pos::new(3, 4));
    }

    #[test]
    fn blank_lines_left_alone_where_they_belong_at_zero() {
        // Between top-level items, in Python, a C directive, and with the rules off.
        let mut b = buffer("java", "class A {\n}\n\n", Pos::new(2, 0));
        b.insert_char('c');
        assert_eq!(b.lines[2], "c");
        let mut b = buffer("python", "def f():\n    x = 1\n\n", Pos::new(2, 0));
        b.insert_char('d');
        assert_eq!(b.lines[2], "d");
        let mut b = buffer("c", "int f() {\n    x();\n\n}", Pos::new(2, 0));
        b.insert_char('#');
        assert_eq!(b.lines[2], "#");
        let mut b = buffer("java", "void f() {\n    x();\n\n}", Pos::new(2, 0));
        b.smart_indent = false;
        b.insert_char('y');
        assert_eq!(b.lines[2], "y");
    }

    /// A closing brace typed on an emptied line still lines up with its opener.
    #[test]
    fn a_closing_brace_on_an_emptied_line() {
        let mut b = buffer(
            "java",
            "class A {\n    void f() {\n        x();\n\n",
            Pos::new(3, 0),
        );
        b.insert_char('}');
        assert_eq!(b.lines[3], "    }");
    }
}

#[cfg(test)]
mod move_line_tests {
    use crate::editor::{Buffer, Pos};
    use crate::highlight::HlCache;

    fn buffer(lang: &str, text: &str, at: Pos) -> Buffer {
        let mut b = Buffer::from_text(1, None, text, HlCache::new("Plain Text".into()));
        b.lang = Some(lang.into());
        b.indent_unit = "    ".into();
        b.tab_size = 4;
        b.goto(at);
        b
    }

    /// Moving a line takes the level of wherever it lands, step by step, and moving it
    /// back puts it back where it was.
    #[test]
    fn a_moved_line_follows_the_level_where_it_lands() {
        let text = "void f() {\n    a();\n}\nint x;";
        let mut b = buffer("java", text, Pos::new(3, 2));
        b.move_lines(true);
        assert_eq!(b.text(), "void f() {\n    a();\n    int x;\n}");
        assert_eq!(
            b.cursor,
            Pos::new(2, 6),
            "the caret stays on the same character"
        );
        b.move_lines(true);
        assert_eq!(b.text(), "void f() {\n    int x;\n    a();\n}");
        b.move_lines(true);
        assert_eq!(b.text(), "int x;\nvoid f() {\n    a();\n}");
        b.move_lines(false);
        b.move_lines(false);
        b.move_lines(false);
        assert_eq!(b.text(), text);
    }

    #[test]
    fn into_and_out_of_a_braceless_body_and_nested_blocks() {
        let mut b = buffer("lakescript", "if ($a)\n    x();\ny();", Pos::new(2, 0));
        b.move_lines(true);
        // The line it swapped with keeps its indentation (so moving back restores it).
        assert_eq!(b.text(), "if ($a)\n    y();\n    x();");
        b.move_lines(false);
        assert_eq!(b.text(), "if ($a)\n    x();\ny();");
        let mut b = buffer(
            "rust",
            "fn f() {\n    if a {\n        b();\n    }\n    c();\n}",
            Pos::new(4, 4),
        );
        b.move_lines(true);
        assert_eq!(
            b.text(),
            "fn f() {\n    if a {\n        b();\n        c();\n    }\n}"
        );
    }

    #[test]
    fn a_moved_block_keeps_its_shape() {
        let text = "void f() {\n}\nif (a) {\n    x();\n}";
        let mut b = buffer("java", text, Pos::new(2, 0));
        b.anchor = Some(Pos::new(4, 1));
        b.move_lines(true);
        assert_eq!(b.text(), "void f() {\n    if (a) {\n        x();\n    }\n}");
        assert_eq!((b.anchor, b.cursor), (Some(Pos::new(3, 5)), Pos::new(1, 4)));
        b.move_lines(false);
        assert_eq!(b.text(), text);
    }

    /// In well-indented files, moving any line any number of steps up and back down (or
    /// down and back up) gives the file back exactly as it was.
    #[test]
    fn moving_there_and_back_restores_the_file() {
        let files = [
            (
                "java",
                "class A {\n    void f(int x) {\n        if (x > 0)\n            g(x);\n        for (int i = 0; i < x; i++) {\n            h(i,\n                i + 1);\n        }\n        switch (x) {\n            case 1:\n                a();\n                break;\n            default:\n                b();\n        }\n    }\n}",
            ),
            (
                "rust",
                "fn main() {\n    let v = vec![\n        1,\n        2,\n    ];\n    match v.len() {\n        0 => {\n            empty();\n        }\n        n => go(n),\n    }\n}\n\nfn other() {}",
            ),
            (
                "lakescript",
                "void add(string $name) {\n    if (!$errors.has($name))\n        $errors[$name] = [];\n    $errors[$name]?.push('x');\n}\noutln($seen);",
            ),
            (
                "javascript",
                "const o = {\n    a: 1,\n    b: [\n        2,\n    ],\n};\nfunction f() {\n    if (a)\n        return 1;\n    return 2;\n}",
            ),
        ];
        for (lang, text) in files {
            let n = text.lines().count();
            for start in 0..n {
                for steps in 1..n {
                    for up_first in [true, false] {
                        let mut b = buffer(lang, text, Pos::new(start, 0));
                        let mut moved = 0;
                        for _ in 0..steps {
                            let before = b.cursor.line;
                            b.move_lines(up_first);
                            if b.cursor.line != before {
                                moved += 1;
                            }
                        }
                        for _ in 0..moved {
                            b.move_lines(!up_first);
                        }
                        assert_eq!(
                            b.text(),
                            text,
                            "{lang}: line {start} moved {moved} {} and back",
                            if up_first { "up" } else { "down" }
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn one_undo_step_and_where_it_stays_put() {
        let mut b = buffer("java", "void f() {\n}\nint x;", Pos::new(2, 0));
        b.move_lines(true);
        assert_eq!(b.text(), "void f() {\n    int x;\n}");
        b.undo();
        assert_eq!(b.text(), "void f() {\n}\nint x;");
        // Python, other languages and the setting off: lines move as they are.
        let mut b = buffer("python", "def f():\n    x = 1\ny = 2", Pos::new(2, 0));
        b.move_lines(true);
        assert_eq!(b.text(), "def f():\ny = 2\n    x = 1");
        let mut b = buffer("ruby", "def f\n  x\nend\ny", Pos::new(3, 0));
        b.move_lines(true);
        assert_eq!(b.text(), "def f\n  x\ny\nend");
        let mut b = buffer("java", "void f() {\n}\nint x;", Pos::new(2, 0));
        b.smart_indent = false;
        b.move_lines(true);
        assert_eq!(b.text(), "void f() {\nint x;\n}");
    }
}
