//! `.editorconfig` files: the settings they give a file (found by walking up from it, with
//! the `ec4rs` crate, which follows the EditorConfig spec's globs and precedence).

use std::path::Path;

use ec4rs::property::{
    Charset, EndOfLine, FinalNewline, IndentSize, IndentStyle, TabWidth, TrimTrailingWs,
};

/// What `.editorconfig` says about one file (None: it doesn't say).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// Indent with tabs (true) or spaces.
    pub tabs: Option<bool>,
    /// Columns per indentation level.
    pub indent_size: Option<usize>,
    /// Columns a tab character shows as.
    pub tab_width: Option<usize>,
    /// Line breaks when saving: CRLF (true) or LF. (`cr` isn't supported.)
    pub crlf: Option<bool>,
    /// The encoding for a file that doesn't exist yet.
    pub charset: Option<crate::encoding::TextEncoding>,
    pub trim_trailing_whitespace: Option<bool>,
    pub insert_final_newline: Option<bool>,
}

impl Rules {
    pub fn for_file(path: &Path) -> Rules {
        let mut p = match ec4rs::properties_of(path) {
            Ok(p) => p,
            Err(e) => {
                crate::log::warn("editorconfig", format!("{}: {e}", path.display()));
                return Rules::default();
            }
        };
        // indent_size = tab → tab_width, tab_width defaults to indent_size.
        p.use_fallbacks();
        let size = |n: usize| (1..=16).contains(&n).then_some(n);
        Rules {
            tabs: p.get::<IndentStyle>().ok().map(|s| s == IndentStyle::Tabs),
            indent_size: match p.get::<IndentSize>() {
                Ok(IndentSize::Value(n)) => size(n),
                _ => None,
            },
            tab_width: match p.get::<TabWidth>() {
                Ok(TabWidth::Value(n)) => size(n),
                _ => None,
            },
            crlf: match p.get::<EndOfLine>() {
                Ok(EndOfLine::Lf) => Some(false),
                Ok(EndOfLine::CrLf) => Some(true),
                _ => None,
            },
            charset: p.get::<Charset>().ok().map(|c| {
                use crate::encoding::TextEncoding;
                use encoding_rs::{UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
                let (encoding, bom) = match c {
                    Charset::Utf8 => (UTF_8, false),
                    Charset::Utf8Bom => (UTF_8, true),
                    // encoding_rs reads "latin1" as Windows-1252, as browsers do.
                    Charset::Latin1 => (WINDOWS_1252, false),
                    Charset::Utf16Le => (UTF_16LE, true),
                    Charset::Utf16Be => (UTF_16BE, true),
                };
                TextEncoding { encoding, bom }
            }),
            trim_trailing_whitespace: match p.get::<TrimTrailingWs>() {
                Ok(TrimTrailingWs::Value(b)) => Some(b),
                _ => None,
            },
            insert_final_newline: match p.get::<FinalNewline>() {
                Ok(FinalNewline::Value(b)) => Some(b),
                _ => None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_nearest_sections_with_root_and_globs() {
        let d = std::env::temp_dir().join(format!("farsub-ec-{}", std::process::id()));
        let sub = d.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            d.join(".editorconfig"),
            "root = true\n[*]\nindent_style = space\nindent_size = 4\nend_of_line = lf\n\
             insert_final_newline = true\n[*.md]\ntrim_trailing_whitespace = false\n\
             [Makefile]\nindent_style = tab\n",
        )
        .unwrap();
        std::fs::write(sub.join(".editorconfig"), "[*.rs]\nindent_size = 2\ncharset = utf-8-bom\n").unwrap();
        let r = Rules::for_file(&sub.join("a.rs"));
        assert_eq!(r.tabs, Some(false));
        assert_eq!(r.indent_size, Some(2), "the nearer file wins");
        assert_eq!(r.tab_width, Some(2), "tab_width falls back to indent_size");
        assert_eq!(r.crlf, Some(false));
        assert_eq!(r.insert_final_newline, Some(true));
        assert_eq!(r.trim_trailing_whitespace, None);
        assert!(r.charset.is_some_and(|c| c.bom));
        let m = Rules::for_file(&d.join("Makefile"));
        assert_eq!(m.tabs, Some(true));
        assert_eq!(Rules::for_file(&d.join("x.md")).trim_trailing_whitespace, Some(false));
        let _ = std::fs::remove_dir_all(&d);
    }
}
