//! Configuration, all data-driven. Built-in defaults live in `runtime/` (embedded at build
//! time); the user's config folder overrides any of them:
//!
//! ```text
//! ~/.config/farsub/
//!   config.toml          [editor] settings (+ optional [[languages]] / [[servers]])
//!   languages/*.toml     one language per file (same name replaces a built-in)
//!   servers/*.toml       language servers, nvim-lspconfig style, with mason-style [install]
//!   keymap.toml          extra/overriding [[keys]]
//!   menus.toml           replaces the menu layout
//!   Packages/            FarSub packages: themes/*.toml, queries/<grammar>/highlights.scm, icons.toml
//! ~/.local/share/farsub/servers/<name>/   servers installed by the server manager
//! ```

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/runtime_files.rs"));

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct EditorConfig {
    /// Size of the editor text, in points (Cmd+= / Cmd+- change it for the session).
    pub font_size: f32,
    /// The editor font: an installed font family ("" = the built-in one). Preferences ›
    /// Select Font picks it.
    pub font_face: String,
    /// The interface font (sidebar, menus, tabs, panels, the Markdown preview): an installed
    /// font family ("" = this system's own, e.g. San Francisco on macOS). Preferences ›
    /// Select UI Font picks it.
    pub ui_font: String,
    /// Scale for the whole interface (all fonts, widgets, spacing), like browser zoom.
    /// 1.0 = 100%. Separate from font_size, which only sizes the editor text.
    pub ui_scale: f32,
    /// Columns per indentation level (a language or the file itself can override it).
    pub tab_size: usize,
    /// Indent with tabs instead of spaces.
    pub use_tabs: bool,
    /// Color theme by name (Preferences › Select Theme lists them).
    pub theme: String,
    /// Show the sidebar in windows that have folders open.
    pub show_sidebar: bool,
    /// Show the menu bar inside the window (macOS uses the system menu bar instead).
    pub show_menu_bar: bool,
    /// List hidden files and folders (names starting with a dot) in the sidebar. A
    /// project's `[settings]` can turn it off; the `.` key flips it for the window.
    pub show_hidden_files: bool,
    /// Animate sidebar folders opening/closing.
    pub animations: bool,
    /// Opening a file selects it in the sidebar (expanding its folders) and scrolls to it.
    pub reveal_opened_file: bool,
    /// Vertical lines at each indentation level .
    pub indent_guides: bool,
    /// Highlight the line the cursor is on (off by default).
    pub highlight_current_line: bool,
    /// Mark lines changed since the last git commit in the gutter.
    pub git_gutter: bool,
    /// Highlight the bracket matching the one at the cursor.
    pub match_brackets: bool,
    /// Enter indents by the code's structure (a braceless `if` body, the end of a
    /// statement, Python blocks) and closing brackets line up with their opener as they're
    /// typed. Off: Enter keeps the line's indentation (one level more after an opener).
    pub smart_indent: bool,
    /// Enter on a line holding only indentation empties it.
    pub trim_automatic_white_space: bool,
    /// Format with the language server before saving (Cmd+S).
    pub format_on_save: bool,
    /// Remove spaces and tabs at line ends when saving (`.editorconfig` can override).
    pub trim_trailing_whitespace: bool,
    /// End the file with a line break when saving (`.editorconfig` can override).
    pub insert_final_newline: bool,
    /// Wrap long lines at the pane width (View: Toggle Word Wrap changes it per file).
    pub word_wrap: bool,
    /// Shell for the terminal panel: a program name or path (default: $SHELL; on
    /// Windows PowerShell, `pwsh` when installed, else `powershell.exe`).
    pub terminal_shell: Option<String>,
    /// Install a file's tree-sitter grammar in the background as soon as it's opened,
    /// instead of asking. Language servers are never installed this way: Tools ›
    /// Language Servers installs them.
    pub auto_install: bool,
    /// Languages whose language servers don't run ("*": all). In a project's
    /// `[settings]` it applies to the whole project; a `[[folders]]` entry has its own.
    pub lsp_disabled: Vec<String>,
    /// File icons in the sidebar, tabs and Goto Anything.
    pub file_icons: bool,
    /// Use only this icon package (a folder in Packages/ with an icons.toml); empty or
    /// unset: built-in icons plus every installed icon package.
    pub icon_theme: Option<String>,
    /// How the caret animates: "smooth" (fades in and out), "blink", or "solid".
    pub caret_style: CaretStyle,
    /// Pixels added to the 1px caret width.
    pub caret_extra_width: f32,
    /// Pixels the caret reaches above the line.
    pub caret_extra_top: f32,
    /// Pixels the caret reaches below the line.
    pub caret_extra_bottom: f32,
    /// Keep unsaved changes across restarts instead of asking on quit.
    pub hot_exit: bool,
    /// Start without arguments → reopen the last project/folders.
    pub restore_session: bool,
    /// Per language (by name), which highlighter to use, over the language's own choice:
    /// `{ markdown = "tree-sitter" }`.
    pub highlighter: BTreeMap<String, Highlighter>,
    /// Track coding time with WakaTime (off by default). Needs wakatime-cli and an API
    /// key in ~/.wakatime.cfg; "WakaTime: Set API Key…" sets it.
    pub wakatime: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        EditorConfig {
            font_size: 14.0,
            font_face: String::new(),
            ui_font: String::new(),
            ui_scale: 1.0,
            tab_size: 4,
            use_tabs: false,
            theme: "Monokai Extended".into(),
            show_sidebar: true,
            // macOS gets the native menu bar instead.
            show_menu_bar: !cfg!(target_os = "macos"),
            show_hidden_files: true,
            animations: true,
            reveal_opened_file: true,
            indent_guides: true,
            smart_indent: true,
            highlight_current_line: false,
            git_gutter: true,
            match_brackets: true,
            trim_automatic_white_space: false,
            format_on_save: false,
            trim_trailing_whitespace: false,
            insert_final_newline: false,
            word_wrap: true,
            terminal_shell: None,
            auto_install: true,
            lsp_disabled: Vec::new(),
            file_icons: true,
            icon_theme: None,
            caret_style: CaretStyle::Smooth,
            caret_extra_width: 1.5,
            caret_extra_top: 1.0,
            caret_extra_bottom: 1.0,
            hot_exit: true,
            restore_session: true,
            highlighter: BTreeMap::new(),
            wakatime: false,
        }
    }
}

/// How a language is highlighted.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Default, schemars::JsonSchema)]
pub enum Highlighter {
    /// Its tree-sitter grammar; the regex grammar while there's none (installing, can't
    /// be compiled, doesn't exist).
    #[default]
    #[serde(rename = "tree-sitter")]
    TreeSitter,
    /// Always the regex grammar (bat's set), even with a tree-sitter one.
    #[serde(rename = "regex")]
    Regex,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CaretStyle {
    /// Fades out and back in (the default).
    #[default]
    Smooth,
    /// Hard on/off blinking.
    Blink,
    /// Always visible.
    Solid,
}

/// One file-icon rule from icons.toml.
#[derive(Clone, Debug, Deserialize, Default, PartialEq)]
pub struct IconDef {
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub color: String,
    /// A PNG or SVG instead of the label badge; resolved to an absolute path for
    /// packages and the user's icons.toml, `icons/<name>.svg` for the built-in logos.
    #[serde(default)]
    pub image: Option<String>,
    /// Draw the image in one colour: "text" (the theme's text colour, for black logos
    /// that would vanish on dark themes) or "#RRGGBB". Its own colours otherwise.
    #[serde(default)]
    pub tint: Option<String>,
}

/// A built-in icon image (`icons/<name>.svg` in runtime/), if the path names one.
pub fn builtin_icon(path: &Path) -> Option<&'static [u8]> {
    let p = path.to_str()?;
    RUNTIME_ICONS.iter().find(|(n, _)| *n == p).map(|(_, b)| *b)
}

#[derive(Deserialize, Default)]
struct IconsFile {
    #[serde(default)]
    icons: Vec<IconDef>,
    #[serde(default)]
    default: Option<IconDef>,
    #[serde(default)]
    folder_color: Option<String>,
    #[serde(default)]
    folder_image: Option<String>,
    #[serde(default)]
    folder_open_image: Option<String>,
}

/// "#RRGGBB" → (r, g, b).
pub fn parse_hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

impl Config {
    /// The icon rule for a file name: exact names first, then the longest matching
    /// extension (so `a.d.ts` can differ from `.ts`); later rules win ties.
    pub fn icon_for(&self, file_name: &str) -> Option<&IconDef> {
        if let Some(d) = self
            .icons
            .iter()
            .rev()
            .find(|d| d.names.iter().any(|n| n == file_name))
        {
            return Some(d);
        }
        let lower = file_name.to_lowercase();
        let mut best: Option<(&IconDef, usize)> = None;
        for d in self.icons.iter().rev() {
            for e in &d.extensions {
                let e = e.to_lowercase();
                if lower.len() > e.len()
                    && lower.ends_with(&e)
                    && lower.as_bytes()[lower.len() - e.len() - 1] == b'.'
                    && best.is_none_or(|(_, l)| e.len() > l)
                {
                    best = Some((d, e.len()));
                }
            }
        }
        best.map(|(d, _)| d).or(self.icon_default.as_ref())
    }
}

/// How to install a server (like a mason.nvim package). One source is used.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct InstallSpec {
    /// npm packages installed into the server's folder.
    #[serde(default)]
    pub npm: Vec<String>,
    /// pip packages installed into a virtualenv in the server's folder.
    #[serde(default)]
    pub pip: Vec<String>,
    /// A crate installed with `cargo install`.
    #[serde(default)]
    pub cargo: Option<String>,
    /// A Go package installed with `go install` ("golang.org/x/tools/gopls@latest").
    #[serde(default)]
    pub go: Option<String>,
    /// Shell script run in the install folder ($FARSUB_INSTALL_DIR); `bin` is relative to it.
    #[serde(default)]
    pub script: Option<String>,
    /// A prebuilt binary from a GitHub release (like Mason's github source).
    #[serde(default)]
    pub github: Option<GithubSource>,
    /// A download from a fixed URL per platform (`[install.url.assets]`).
    #[serde(default)]
    pub url: Option<UrlSource>,
    /// Commands run after the download (or on their own), without a shell so they work
    /// the same everywhere: `[[install.run]] command = "gem", args = [..]`. In args, `{dir}`
    /// is the install folder (`{dir/}` with forward slashes, for R / Ruby strings).
    #[serde(default)]
    pub run: Vec<RunStep>,
    /// Programs the install (or the server) needs on PATH, e.g. `["java"]`.
    #[serde(default)]
    pub needs: Vec<String>,
    /// What to tell the user when one of `needs` is missing.
    #[serde(default)]
    pub needs_hint: Option<String>,
    /// Executable name if it differs from the server's `command`.
    #[serde(default)]
    pub bin: Option<String>,
    /// The executable's file name on Windows when it isn't `<bin>.exe` (e.g. a `.bat`).
    #[serde(default)]
    pub bin_windows: Option<String>,
    /// Generate a launcher script that runs a program with fixed arguments and
    /// environment (Java servers, `R`, gems with their own GEM_HOME); it becomes the
    /// server's executable.
    #[serde(default)]
    pub wrapper: Option<Wrapper>,
    /// Single files downloaded into the install folder as they are, after the main
    /// source (`[[install.files]] url = "…", path = "lombok.jar"`): agents, extensions.
    #[serde(default)]
    pub files: Vec<FileDownload>,
    /// Raised when the recipe changes in a way an existing install lacks (a new file, new
    /// launcher arguments): installs made by an older revision count as not installed,
    /// so the server is offered for installing again.
    #[serde(default)]
    pub revision: u32,
}

/// `[[install.files]]`: one file downloaded as it is.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct FileDownload {
    pub url: String,
    /// Where to save it, relative to the install folder.
    pub path: String,
}

/// `[[install.run]]`: one command of an install.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct RunStep {
    /// A program on PATH, or a path under the install folder (`{dir}/cs`).
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// `[install.url]`: download URLs keyed by platform, like the github source's assets.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct UrlSource {
    #[serde(default)]
    pub assets: HashMap<String, String>,
    /// Name to save a single-file download as (it isn't an archive).
    #[serde(default)]
    pub file: Option<String>,
}

/// `[install.wrapper]`: the launcher FarSub writes into the install folder.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct Wrapper {
    /// A program on PATH (resolved when installing), or a path under the install folder
    /// (`{dir}/bin/ruby-lsp`, may contain `*`).
    pub command: String,
    /// `command` on Windows, when it differs.
    #[serde(default)]
    pub command_windows: Option<String>,
    /// Arguments before the server's own: `{dir}`, `{os}` (mac, linux, win), `{arm}`
    /// ("_arm" on ARM CPUs), `{root_id}` (a per-project id), `*` globs (the last match).
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

/// The entry for this OS/CPU in an assets map: "<os>-<arch>", then "<os>", then "all".
pub fn platform_asset(assets: &HashMap<String, String>) -> Option<&str> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    assets
        .get(&format!("{os}-{arch}"))
        .or_else(|| assets.get(os))
        .or_else(|| assets.get("all"))
        .map(String::as_str)
}

/// `[install.github]`: download a release asset, extract it, find the executable.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct GithubSource {
    /// "owner/name"
    pub repo: String,
    /// Release tag; the latest release when absent.
    #[serde(default)]
    pub tag: Option<String>,
    /// Asset name glob per platform: "<os>-<arch>" (os: macos, linux, windows; arch:
    /// x86_64, aarch64) or just "<os>" for any architecture.
    #[serde(default)]
    pub assets: HashMap<String, String>,
    /// Name to save a single-file download as (e.g. `cs` for coursier's `.gz`).
    #[serde(default)]
    pub file: Option<String>,
}

impl GithubSource {
    /// The asset glob for this machine, if the project ships one.
    pub fn asset_for_this_platform(&self) -> Option<&str> {
        platform_asset(&self.assets)
    }
}

impl InstallSpec {
    /// Whether this recipe can install on the current OS/CPU.
    pub fn supported_here(&self) -> bool {
        let gh = self
            .github
            .as_ref()
            .is_none_or(|g| g.asset_for_this_platform().is_some());
        let url = self
            .url
            .as_ref()
            .is_none_or(|u| platform_asset(&u.assets).is_some());
        gh && url
    }

    pub fn source(&self) -> String {
        if !self.npm.is_empty() {
            format!("npm: {}", self.npm.join(" "))
        } else if !self.pip.is_empty() {
            format!("pip: {}", self.pip.join(" "))
        } else if let Some(c) = &self.cargo {
            format!("cargo: {c}")
        } else if let Some(g) = &self.go {
            format!("go: {g}")
        } else if let Some(g) = &self.github {
            format!("github: {}", g.repo)
        } else if let Some(u) = &self.url {
            let url = platform_asset(&u.assets).unwrap_or("");
            let host = url.split('/').nth(2).unwrap_or(url);
            format!("download: {host}")
        } else if let Some(r) = self.run.first() {
            format!(
                "{}: {}",
                r.command,
                r.args.last().map(String::as_str).unwrap_or("")
            )
        } else if self.script.is_some() {
            "script".into()
        } else {
            "none".into()
        }
    }
}

/// A language server definition (like an nvim-lspconfig entry).
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct ServerConfig {
    /// The name languages list in `servers` (servers/<name>.toml: defaults to the file name).
    #[serde(default)]
    pub name: String,
    /// The executable: a program on PATH, or the one FarSub installed (`[install]`).
    pub command: String,
    /// Arguments; `${root}`, `${root_id}`, `${home}` and `${install_dir}` are replaced.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment variables for the server.
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Files or folders marking the project root (globs allowed: "*.csproj"); the nearest
    /// folder holding one is the root, else the git root.
    #[serde(default)]
    pub root_markers: Vec<String>,
    /// One line shown in Tools › Language Servers.
    #[serde(default)]
    pub description: String,
    /// Sent as `initializationOptions`.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Value>")]
    pub initialization_options: Option<toml::Value>,
    /// Answers `workspace/configuration`, keyed by section.
    #[serde(default)]
    #[schemars(with = "Option<serde_json::Value>")]
    pub settings: Option<toml::Value>,
    /// Addresses that aren't files, by scheme, and the request that gets their text
    /// (sent `{"uri": …}`): `jdt = "java/classFileContents"` lets Goto Definition open a
    /// class from a library jar. They open as read-only tabs.
    #[serde(default)]
    pub contents: HashMap<String, String>,
    #[serde(default)]
    pub install: Option<InstallSpec>,
}

#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct LanguageConfig {
    /// The language's id (languages/<name>.toml): a same-named entry replaces it.
    pub name: String,
    /// LSP languageId (defaults to `name`).
    #[serde(default)]
    pub language_id: Option<String>,
    /// File extensions without the dot: ["rs"].
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Exact file names, e.g. "Makefile".
    #[serde(default)]
    pub filenames: Vec<String>,
    /// Regex matched against the first line (shebangs), e.g. "^#!.*python".
    #[serde(default)]
    pub first_line: Option<String>,
    /// Line comment marker for Toggle Comment ("//", "#").
    #[serde(default)]
    pub comment: Option<String>,
    /// Block comment markers, used by Toggle Comment when there's no line comment
    /// (["<!--", "-->"], ["/*", "*/"]): each line is wrapped in them.
    #[serde(default)]
    pub block_comment: Option<(String, String)>,
    /// Indentation width for this language, over the editor's `tab_size`.
    #[serde(default)]
    pub tab_size: Option<usize>,
    /// Indent this language with tabs (or not), over the editor's `use_tabs`.
    #[serde(default)]
    pub use_tabs: Option<bool>,
    /// Extra project-root markers (servers have their own).
    #[serde(default)]
    pub roots: Vec<String>,
    /// Display name ("C++", "JavaScript"); defaults to `name`.
    #[serde(default)]
    pub title: Option<String>,
    /// Tree-sitter grammar for highlighting (defaults to `name`); see `grammars.rs`.
    #[serde(default)]
    pub grammar: Option<String>,
    /// "tree-sitter" (default) or "regex"; the settings' `highlighter` map overrides it.
    #[serde(default)]
    pub highlighter: Option<Highlighter>,
    /// Regex grammar (by name, e.g. "Bourne Again Shell") for the regex fallback
    /// used while there's no tree-sitter grammar. Default: found by title, name or file
    /// extension; `""` turns the fallback off.
    #[serde(default)]
    pub fallback_syntax: Option<String>,
    /// Server names, tried in order; the first installed one runs.
    #[serde(default)]
    pub servers: Vec<String>,
    /// Inline server (older config style); becomes a server named after the language.
    #[serde(default)]
    pub server: Option<ServerConfig>,
}

impl LanguageConfig {
    pub fn title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }

    pub fn grammar_name(&self) -> &str {
        self.grammar.as_deref().unwrap_or(&self.name)
    }

    pub fn language_id(&self) -> &str {
        self.language_id.as_deref().unwrap_or(&self.name)
    }

    /// The file is this language's by its name or its extension. `exact`: the extension
    /// must match in case too (`.C` is C++, `.c` is C); otherwise case is ignored
    /// (`README.MD`), which `Config::language_for` tries only after exact matches.
    pub fn matches_path(&self, path: &Path, exact: bool) -> bool {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if self.filenames.iter().any(|f| f == name) {
            return true;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        !ext.is_empty()
            && self.extensions.iter().any(|e| {
                if exact {
                    e == ext
                } else {
                    e.eq_ignore_ascii_case(ext)
                }
            })
    }

    pub fn matches_first_line(&self, line: &str) -> bool {
        self.first_line
            .as_deref()
            .and_then(|r| regex::Regex::new(r).ok())
            .is_some_and(|re| re.is_match(line))
    }
}

#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct KeyBinding {
    /// The keys: "Cmd+Shift+P", or a chord "Cmd+K Cmd+B". Cmd is Cmd on macOS and Ctrl
    /// elsewhere; also Ctrl, Shift, Alt.
    pub keys: String,
    /// Command id; "" or "none" unbinds the key in that context.
    #[schemars(schema_with = "crate::schemas::command_id")]
    pub command: String,
    /// Where the binding applies: "global" (default), "editor" or "sidebar".
    #[serde(default)]
    #[schemars(schema_with = "crate::schemas::key_context")]
    pub context: Option<String>,
    /// Only on these systems: "macos", "windows", "linux".
    #[serde(default)]
    #[schemars(schema_with = "crate::schemas::platforms")]
    pub platforms: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
pub struct KeyDoc {
    pub section: String,
    pub keys: String,
    pub description: String,
}

#[derive(Clone, Debug, Deserialize, Default, PartialEq)]
pub struct MenuDef {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Deserialize, Default, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct FileConfig {
    /// Editor settings; every one is listed with its default in Preferences: Settings.
    #[serde(default)]
    editor: Option<EditorConfig>,
    /// Languages to add, or replace by name (also: languages/<name>.toml).
    #[serde(default)]
    languages: Vec<LanguageConfig>,
    /// Language servers to add, or replace by name (also: servers/<name>.toml).
    #[serde(default)]
    servers: Vec<ServerConfig>,
}

#[derive(Deserialize, Default, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct KeymapFile {
    /// Key bindings; one for the same keys and context replaces the default.
    #[serde(default)]
    keys: Vec<KeyBinding>,
    /// Extra lines for Help › Keyboard Shortcuts (keys the editor handles itself).
    #[serde(default)]
    docs: Vec<KeyDoc>,
}

#[derive(Deserialize, Default)]
struct MenusFile {
    #[serde(default)]
    menu: Vec<MenuDef>,
    /// Right-click menus by place: editor, sidebar, tab, terminal, console.
    #[serde(default)]
    context: HashMap<String, ContextDef>,
}

#[derive(Clone, Debug, Deserialize, Default, PartialEq)]
pub struct ContextDef {
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub editor: EditorConfig,
    pub languages: Vec<LanguageConfig>,
    pub servers: Vec<ServerConfig>,
    pub keys: Vec<KeyBinding>,
    pub docs: Vec<KeyDoc>,
    pub menus: Vec<MenuDef>,
    /// Right-click menus (context name → items).
    pub context_menus: HashMap<String, Vec<String>>,
    /// Installable grammar recipes (grammars/*.toml).
    pub grammars: Vec<crate::grammar_install::GrammarRecipe>,
    /// Kinds of project and their tasks (`tasks/<name>.toml`), sorted by name.
    pub tasks: Vec<crate::tasks::TaskSet>,
    /// Their output link patterns, compiled (plus the generic `path:line:col`).
    pub link_patterns: Vec<regex::Regex>,
    /// File icons (icons.toml): later entries win.
    pub icons: Vec<IconDef>,
    pub icon_default: Option<IconDef>,
    pub folder_color: Option<String>,
    /// Folder images from an icon package: (closed, open).
    pub folder_images: (Option<PathBuf>, Option<PathBuf>),
    /// Icon packages whose icons.toml was loaded.
    pub icon_packages: Vec<String>,
    /// The main config.toml.
    pub path: Option<PathBuf>,
    /// Where installed servers go.
    pub data_dir: Option<PathBuf>,
    pub error: Option<String>,
}

pub fn config_path() -> Option<PathBuf> {
    if let Some(x) = std::env::var_os("FARSUB_CONFIG") {
        return Some(PathBuf::from(x));
    }
    Some(crate::paths::config_dir()?.join("config.toml"))
}

/// The user's keymap file: keymap.toml next to the settings file.
pub fn keymap_path(config_file: &Path) -> PathBuf {
    config_file.with_file_name("keymap.toml")
}

/// The file a new user keymap starts as.
pub const KEYMAP_TEMPLATE: &str = r##"# Your key bindings. They're added to the defaults in the other pane (Preferences: Key
# Bindings); one for the same keys (and context) replaces the default. Save to apply.
#
# [[keys]]
# keys = "Cmd+K"           # Cmd is Cmd on macOS and Ctrl elsewhere; also Ctrl, Shift, Alt
# command = "hover"        # a command id (all are listed in the other pane); "" unbinds
# context = "editor"       # optional: "global" (default), "editor" or "sidebar"
# platforms = ["macos"]    # optional: only on these ("macos", "windows", "linux")
"##;

/// The read-only "Default Key Bindings" reference: every command id with its name, then
/// the built-in keymap as it is.
pub fn default_keymap_reference() -> String {
    let builtin = RUNTIME_FILES
        .iter()
        .find(|(n, _)| *n == "keymap.toml")
        .map_or("", |(_, t)| *t);
    let ids: Vec<(String, &str)> = crate::commands::COMMANDS
        .iter()
        .map(|&(c, name, _)| (crate::commands::id(c), name))
        .collect();
    let w = ids.iter().map(|(i, _)| i.len()).max().unwrap_or(0);
    let mut s = String::from(
        "# FarSub default key bindings (read-only reference).\n\
         #\n\
         # Don't edit this file: copy the bindings you want to change into your keymap (the\n\
         # other pane) and save it there.\n\
         #\n\
         # Every command you can bind (command = \"<id>\"):\n#\n",
    );
    for (id, name) in &ids {
        s.push_str(&format!("#   {id:<w$}  {name}\n"));
    }
    s.push_str("\n# ---- The built-in bindings\n\n");
    s.push_str(builtin);
    s
}

/// Set `key = value` (value already in TOML syntax) under `[editor]` in the user's config
/// file, keeping everything else in it as it is.
pub fn set_editor_setting(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| TEMPLATE.to_string());
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let new = format!("{key} = {value}");
    let header = lines.iter().position(|l| l.trim() == "[editor]");
    match header {
        Some(h) => {
            let end = lines[h + 1..]
                .iter()
                .position(|l| l.trim_start().starts_with('['))
                .map_or(lines.len(), |i| h + 1 + i);
            let existing = (h + 1..end).find(|&i| {
                let t = lines[i].trim_start();
                t.strip_prefix(key)
                    .is_some_and(|r| r.trim_start().starts_with('='))
            });
            match existing {
                Some(i) => lines[i] = new,
                None => lines.insert(h + 1, new),
            }
        }
        None => {
            lines.push(String::new());
            lines.push("[editor]".into());
            lines.push(new);
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, lines.join("\n") + "\n")
}

/// A string as a TOML value.
pub fn toml_string(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Create `path` (and its folder) with the starter settings if it doesn't exist yet.
/// Failing is fine: the defaults apply, and Preferences: Settings says what went wrong.
pub fn ensure_config_file(path: &Path) {
    if path.exists() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, TEMPLATE);
}

pub fn default_data_dir() -> Option<PathBuf> {
    crate::paths::data_dir()
}

fn upsert<T>(list: &mut Vec<T>, item: T, same: impl Fn(&T, &T) -> bool) {
    match list.iter_mut().find(|x| same(x, &item)) {
        Some(slot) => *slot = item,
        None => list.push(item),
    }
}

impl Config {
    /// Built-in defaults only.
    pub fn builtin() -> Config {
        let mut c = Config {
            editor: EditorConfig::default(),
            ..Default::default()
        };
        let mut errs = vec![];
        for (name, text) in RUNTIME_FILES {
            if let Err(e) = c.merge_file(name, text) {
                errs.push(format!("built-in {name}: {e}"));
            }
        }
        if !errs.is_empty() {
            c.error = Some(errs.join("; "));
        }
        c
    }

    /// The user's config (creating the config folder with a starter config.toml on first
    /// run, so there's always a file to edit).
    pub fn load() -> Config {
        let path = config_path();
        if let Some(p) = &path {
            ensure_config_file(p);
        }
        Self::load_from(path)
    }

    pub fn load_from(path: Option<PathBuf>) -> Config {
        let mut c = Self::builtin();
        c.path = path.clone();
        c.data_dir = default_data_dir();
        let mut errs: Vec<String> = c.error.take().into_iter().collect();
        if let Some(p) = &path {
            if let Some(dir) = p.parent() {
                // Folder overrides first, then config.toml on top.
                for sub in ["languages", "servers", "grammars", "tasks"] {
                    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(sub))
                        .map(|rd| rd.flatten().map(|e| e.path()).collect())
                        .unwrap_or_default();
                    files.sort();
                    for f in files
                        .iter()
                        .filter(|f| f.extension().is_some_and(|e| e == "toml"))
                    {
                        if let Ok(text) = std::fs::read_to_string(f)
                            && let Err(e) = c.merge_file(
                                &format!("{sub}/{}", f.file_name().unwrap().to_string_lossy()),
                                &text,
                            )
                        {
                            errs.push(format!("{}: {e}", f.display()));
                        }
                    }
                }
                for name in ["keymap.toml", "menus.toml"] {
                    let f = dir.join(name);
                    if let Ok(text) = std::fs::read_to_string(&f)
                        && let Err(e) = c.merge_file(name, &text)
                    {
                        errs.push(format!("{}: {e}", f.display()));
                    }
                }
            }
            if let Ok(text) = std::fs::read_to_string(p)
                && let Err(e) = c.merge_str(&text)
            {
                errs.push(format!("{}: {e}", p.display()));
            }
            // After config.toml, so `icon_theme` is known.
            c.load_icon_packages(&mut errs);
        }
        if !errs.is_empty() {
            c.error = Some(errs.join("; "));
        }
        c
    }

    /// Merge one data file, dispatching on its path inside runtime/ or the config folder.
    pub fn merge_file(&mut self, name: &str, text: &str) -> Result<(), String> {
        let err = |e: toml::de::Error| e.message().to_string();
        if name.starts_with("languages/") {
            let l: LanguageConfig = toml::from_str(text).map_err(err)?;
            self.add_language(l);
        } else if name.starts_with("servers/") {
            let mut s: ServerConfig = toml::from_str(text).map_err(err)?;
            if s.name.is_empty() {
                s.name = Path::new(name)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            }
            upsert(&mut self.servers, s, |a, b| a.name == b.name);
        } else if name == "keymap.toml" {
            let k: KeymapFile = toml::from_str(text).map_err(err)?;
            self.keys.extend(k.keys);
            for d in k.docs {
                upsert(&mut self.docs, d, |a, b| {
                    a.section == b.section && a.keys == b.keys
                });
            }
        } else if let Some(file) = name.strip_prefix("grammars/") {
            let mut r: crate::grammar_install::GrammarRecipe = toml::from_str(text).map_err(err)?;
            if r.name.is_empty() {
                r.name = file.trim_end_matches(".toml").to_string();
            }
            upsert(&mut self.grammars, r, |a, b| a.name == b.name);
        } else if let Some(file) = name.strip_prefix("tasks/") {
            let mut t: crate::tasks::TaskSet = toml::from_str(text).map_err(err)?;
            if t.name.is_empty() {
                t.name = file.trim_end_matches(".toml").to_string();
            }
            crate::tasks::check(&t)?;
            upsert(&mut self.tasks, t, |a, b| a.name == b.name);
            self.tasks.sort_by(|a, b| a.name.cmp(&b.name));
            self.link_patterns = crate::tasks::patterns(&self.tasks);
        } else if name == "icons.toml" {
            self.merge_icons(text, None)?;
        } else if name == "menus.toml" {
            let m: MenusFile = toml::from_str(text).map_err(err)?;
            // A file with only [context.*] sections keeps the menu bar as it is.
            if !m.menu.is_empty() {
                self.menus = m.menu;
            }
            for (k, v) in m.context {
                self.context_menus.insert(k, v.items);
            }
        }
        Ok(())
    }

    /// Merge an icons.toml. `base` is the folder image paths are relative to (packages).
    pub fn merge_icons(&mut self, text: &str, base: Option<&Path>) -> Result<(), String> {
        let f: IconsFile = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let abs = |p: Option<String>| -> Option<PathBuf> {
            let p = PathBuf::from(p?);
            Some(match base {
                Some(b) if p.is_relative() => b.join(p),
                _ => p,
            })
        };
        let fix = |mut d: IconDef| {
            d.image = abs(d.image.take()).map(|p| p.to_string_lossy().into_owned());
            d
        };
        self.icons.extend(f.icons.into_iter().map(fix));
        if let Some(d) = f.default {
            self.icon_default = Some(fix(d));
        }
        if f.folder_color.is_some() {
            self.folder_color = f.folder_color;
        }
        if f.folder_image.is_some() || f.folder_open_image.is_some() {
            let closed = abs(f.folder_image);
            let open = abs(f.folder_open_image).or_else(|| closed.clone());
            self.folder_images = (closed, open);
        }
        Ok(())
    }

    /// Packages: grammar recipes from every package; icons from every
    /// `Packages/<name>/icons.toml` (or only `icon_theme`'s), in
    /// name order, then the user's own icons.toml on top.
    fn load_icon_packages(&mut self, errs: &mut Vec<String>) {
        let Some(dir) = self.packages_dir() else {
            return;
        };
        let theme = self.editor.icon_theme.clone().filter(|t| !t.is_empty());
        for name in crate::packages::list(&dir) {
            let pkg = dir.join(&name);
            // Grammar recipes a package provides (from every package).
            if let Ok(rd) = std::fs::read_dir(pkg.join("grammars")) {
                let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                files.sort();
                for f in files
                    .iter()
                    .filter(|f| f.extension().is_some_and(|e| e == "toml"))
                {
                    if let Ok(text) = std::fs::read_to_string(f)
                        && let Err(e) = self.merge_file(
                            &format!("grammars/{}", f.file_name().unwrap().to_string_lossy()),
                            &text,
                        )
                    {
                        errs.push(format!("{}: {e}", f.display()));
                    }
                }
            }
            // Icons only from the chosen icon theme, if one is set.
            if theme.as_ref().is_some_and(|t| *t != name) {
                continue;
            }
            let f = pkg.join("icons.toml");
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            match self.merge_icons(&text, Some(&pkg)) {
                Ok(()) => self.icon_packages.push(name),
                Err(e) => errs.push(format!("{}: {e}", f.display())),
            }
        }
        if let Some(t) = theme
            && !self.icon_packages.contains(&t)
        {
            errs.push(format!("icon_theme: no package \"{t}\" with an icons.toml"));
        }
        if let Some(f) = self.config_dir().map(|d| d.join("icons.toml"))
            && let Ok(text) = std::fs::read_to_string(&f)
            && let Err(e) = self.merge_icons(&text, f.parent())
        {
            errs.push(format!("{}: {e}", f.display()));
        }
    }

    /// Merge a config.toml document.
    pub fn merge_str(&mut self, text: &str) -> Result<(), String> {
        let f: FileConfig = toml::from_str(text).map_err(|e| e.message().to_string())?;
        if let Some(e) = f.editor {
            self.editor = e;
        }
        for s in f.servers {
            upsert(&mut self.servers, s, |a, b| a.name == b.name);
        }
        for l in f.languages {
            self.add_language(l);
        }
        Ok(())
    }

    fn add_language(&mut self, mut l: LanguageConfig) {
        if let Some(mut s) = l.server.take() {
            if s.name.is_empty() {
                s.name = l.name.clone();
            }
            if s.root_markers.is_empty() {
                s.root_markers = l.roots.clone();
            }
            l.servers.retain(|n| n != &s.name);
            l.servers.insert(0, s.name.clone());
            upsert(&mut self.servers, s, |a, b| a.name == b.name);
        }
        upsert(&mut self.languages, l, |a, b| a.name == b.name);
    }

    /// The highlighter a language uses: the settings' choice, else its own, else
    /// tree-sitter.
    pub fn highlighter_for(&self, l: &LanguageConfig) -> Highlighter {
        (self.editor.highlighter.get(&l.name).copied())
            .or(l.highlighter)
            .unwrap_or_default()
    }

    pub fn language_for(&self, path: &Path, first_line: &str) -> Option<&LanguageConfig> {
        // Later entries (user-added) win over earlier ones on conflicting extensions. An
        // extension in the same case wins over one in another case: on Unix `.C` and `.H`
        // are C++, `.c` and `.h` C. (On Windows names are in any case: `MAIN.C` is C.)
        let by_path = |exact| {
            self.languages
                .iter()
                .rev()
                .find(|l| l.matches_path(path, exact))
        };
        (if cfg!(windows) { None } else { by_path(true) })
            .or_else(|| by_path(false))
            .or_else(|| {
                self.languages
                    .iter()
                    .rev()
                    .find(|l| l.matches_first_line(first_line))
            })
    }

    pub fn grammar_recipe(&self, name: &str) -> Option<&crate::grammar_install::GrammarRecipe> {
        self.grammars.iter().find(|g| g.name == name)
    }

    pub fn language(&self, name: &str) -> Option<&LanguageConfig> {
        self.languages.iter().find(|l| l.name == name)
    }

    pub fn server(&self, name: &str) -> Option<&ServerConfig> {
        self.servers.iter().find(|s| s.name == name)
    }

    /// Languages that list a server.
    pub fn languages_using(&self, server: &str) -> Vec<String> {
        self.languages
            .iter()
            .filter(|l| l.servers.iter().any(|s| s == server))
            .map(|l| l.name.clone())
            .collect()
    }

    pub fn config_dir(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
    }

    pub fn packages_dir(&self) -> Option<PathBuf> {
        self.config_dir().map(|d| d.join("Packages"))
    }
}

/// The file a new user settings file starts as (nearly empty; the defaults
/// are shown beside it by Preferences: Settings).
pub const TEMPLATE: &str = r##"# FarSub settings. Anything here overrides the defaults shown in the other pane
# (Preferences: Settings). Copy a line over, change it, save to apply.

[editor]
"##;

/// Every editor setting with its default and an explanation, shown read-only beside the
/// user's file. A test keeps it in sync with `EditorConfig::default()`.
pub const DEFAULT_SETTINGS: &str = r##"# FarSub default settings (read-only reference).
#
# Every setting with its default value. Don't edit this file: copy the lines you want to
# change into your settings file (the other pane) and save it there. Your file only needs
# the settings you change.
#
# Everything else is data too, in your config folder (each overrides the built-ins):
#   languages/<name>.toml   add or replace a language
#   servers/<name>.toml     add or replace a language server (with optional [install])
#   keymap.toml             add/override key bindings: [[keys]] keys = "Cmd+K", command = "hover"
#                           (in key specs, Cmd means Ctrl on Windows and Linux)
#   menus.toml              replace the menu layout and context menus
#   themes/*.toml           color themes; queries/<grammar>/highlights.scm  highlight overrides
#   Packages/               packages adding themes, queries, icons; see "Packages:" commands
# Manage servers with Tools → Language Servers (Command Palette: "LSP: Manage Language Servers").

[editor]
font_size = 14.0
# An installed font family for the editor text, e.g. "JetBrains Mono" ("" = built-in).
# Preferences › Select Font… lists them and sets this for you.
font_face = ""
# An installed font family for the interface and the Markdown preview ("" = the system's
# own). Preferences › Select UI Font… lists them and sets this for you.
ui_font = ""
# Scale the whole interface: fonts, sidebar, tabs, menus, panels (1.25 = 125%).
ui_scale = 1.0
tab_size = 4
use_tabs = false
show_sidebar = true
# In-window menu bar (macOS uses the system menu bar either way).
# show_menu_bar = true
# List dot files and folders (.env, .github…) in the sidebar. A project can set it to false
# in its [settings]; the `.` key in the sidebar flips it for the window.
show_hidden_files = true
animations = true
# Opening a file selects it in the sidebar, expanding its folders and scrolling to it.
reveal_opened_file = true
indent_guides = true
highlight_current_line = false
# Marks for lines added, changed or deleted since the last git commit, beside the line numbers.
git_gutter = true
# Highlight the bracket matching the one at the cursor.
match_brackets = true
# Enter puts the caret where the code's structure says (back out after a braceless if's
# statement, after a statement split over lines, Python blocks), and a closing bracket or
# case label typed first on a line lines up. false: Enter keeps the line's indentation.
smart_indent = true
# Pressing Enter on a line that holds only indentation leaves it empty (no trailing spaces).
# Off by default: blank lines keep their indentation, so the caret is at the right level
# when you come back to them.
trim_automatic_white_space = false
# Format the file with its language server when saving it.
format_on_save = false
# When saving: remove spaces and tabs at the ends of lines, and end the file with a line
# break. A project's .editorconfig (trim_trailing_whitespace, insert_final_newline) wins.
trim_trailing_whitespace = false
insert_final_newline = false
# Wrap long lines at the pane width; View › Word Wrap (Alt+Z) toggles it per file.
word_wrap = true
# Shell for the terminal panel, a program name or path. Default: $SHELL; on Windows
# PowerShell (PowerShell 7's pwsh when installed, else powershell.exe).
# terminal_shell = "/bin/zsh"        # or "cmd.exe", "pwsh", "C:\\msys64\\usr\\bin\\bash.exe"
# Install a file's highlighting grammar automatically (in the background) when it opens.
# Off: FarSub tells you what's missing and you install from the Tools menu. Language
# servers are never installed automatically: Tools › Language Servers installs them.
auto_install = true
# Languages whose language servers don't run, by name ("*" for all): ["python"]. In a
# project file's [settings] it covers that project; a [[folders]] entry can have its own.
lsp_disabled = []
# File icons in the sidebar, tabs and Goto Anything; mapping in icons.toml.
file_icons = true
# Use only one icon package from Packages/ (one with an icons.toml):
# icon_theme = "My Icons"
# Caret: "smooth" (fade in/out), "blink" or "solid"; size in pixels with
# caret_extra_width / caret_extra_top / caret_extra_bottom (width = 1 + extra).
caret_style = "smooth"
caret_extra_width = 1.5
caret_extra_top = 1.0
caret_extra_bottom = 1.0
# Keep unsaved changes when quitting and reopen the last session on start.
hot_exit = true
restore_session = true
# Highlighter per language (by name): "tree-sitter" (its tree-sitter grammar; the regex one
# while there's none) or "regex" (the regex grammar, always). Each language has
# its own default; Markdown uses "regex" (it colors bold, italic, inline code and fenced
# code by language). E.g. { markdown = "tree-sitter", python = "regex" }.
highlighter = {}
# Any bundled theme ("Monokai Extended", "OneHalfDark", "Nord", "Dracula", "GitHub",
# "Solarized (dark)", "Catppuccin Mocha", "gruvbox-dark", …) or one from themes/ or a package.
theme = "Monokai Extended"
# Track coding time with WakaTime (wakatime.com). The API key is kept in ~/.wakatime.cfg,
# shared with WakaTime's other plugins; with this on, the Command Palette has
# "WakaTime: Set API Key…" and "WakaTime: Install wakatime-cli" (downloads it).
wakatime = false

# Example: a language defined inline here instead of languages/lua.toml.
#
# [[languages]]
# name = "lua"
# extensions = ["lua"]
# comment = "--"
# tab_size = 2
# servers = ["lua_ls"]
#
# [[servers]]
# name = "lua_ls"
# command = "lua-language-server"
# root_markers = [".luarc.json", ".git"]
# [servers.settings.Lua]
# diagnostics = { globals = ["vim"] }
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickers_edit_one_setting_and_keep_the_rest() {
        let d = std::env::temp_dir().join(format!("farsub-setset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = d.join("config.toml");
        // A missing file starts from the template.
        set_editor_setting(&f, "font_face", &toml_string("Menlo")).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.contains("[editor]\nfont_face = \"Menlo\""), "{t}");
        // An existing value is replaced in place; comments, other keys and tables stay.
        std::fs::write(
            &f,
            "# mine\n[editor]\nfont_size = 15.0\nfont_face = \"X\" # old\n\n[[languages]]\nname = \"a\"\n",
        )
        .unwrap();
        set_editor_setting(&f, "font_face", &toml_string("Fira \"Code\"")).unwrap();
        set_editor_setting(&f, "theme", &toml_string("Nord")).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert_eq!(
            t,
            "# mine\n[editor]\ntheme = \"Nord\"\nfont_size = 15.0\nfont_face = 'Fira \"Code\"'\n\n[[languages]]\nname = \"a\"\n"
        );
        let c: toml::Value = toml::from_str(&t).unwrap();
        assert_eq!(c["editor"]["font_face"].as_str(), Some("Fira \"Code\""));
        // No [editor] table yet: one is added.
        std::fs::write(&f, "[[languages]]\nname = \"a\"\n").unwrap();
        set_editor_setting(&f, "theme", &toml_string("Nord")).unwrap();
        let c: toml::Value = toml::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(c["editor"]["theme"].as_str(), Some("Nord"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn default_settings_reference_matches_the_code() {
        // The read-only reference shown by Preferences: Settings must parse to exactly the
        // built-in defaults and mention every setting.
        let mut c = Config::builtin();
        c.merge_str(DEFAULT_SETTINGS).unwrap();
        // Platform-dependent / unset by default: documented as comments.
        let want = EditorConfig {
            show_menu_bar: c.editor.show_menu_bar,
            ..EditorConfig::default()
        };
        assert_eq!(c.editor, want);
        let table = toml::Value::try_from(EditorConfig {
            terminal_shell: Some(String::new()),
            ..EditorConfig::default()
        })
        .unwrap();
        for key in table.as_table().unwrap().keys() {
            assert!(
                DEFAULT_SETTINGS.contains(&format!("{key} =")),
                "Default Settings doesn't document `{key}`"
            );
        }
        // A brand-new user file is the short template and is valid.
        let mut u = Config::builtin();
        u.merge_str(TEMPLATE).unwrap();
        assert_eq!(u.editor, EditorConfig::default());
    }

    /// `.c`/`.h` are C and `.C`/`.H` C++ (on Windows any case is C); other extensions
    /// still match in any case.
    #[test]
    fn extension_case_tells_c_from_cpp() {
        let c = Config::builtin();
        let lang = |p: &str| c.language_for(Path::new(p), "").unwrap().name.clone();
        assert_eq!(lang("main.c"), "c");
        assert_eq!(lang("util.h"), "c");
        let upper = if cfg!(windows) { "c" } else { "cpp" };
        assert_eq!(lang("main.C"), upper);
        assert_eq!(lang("util.H"), upper);
        assert_eq!(lang("README.MD"), "markdown");
        assert_eq!(lang("x.RS"), "rust");
    }

    #[test]
    fn builtins_load_and_user_overrides() {
        let c = Config::builtin();
        assert!(c.error.is_none(), "{:?}", c.error);
        assert_eq!(
            c.language_for(Path::new("a/b.rs"), "").unwrap().name,
            "rust"
        );
        assert_eq!(
            c.language_for(Path::new("x.tsx"), "")
                .unwrap()
                .language_id(),
            "typescriptreact"
        );
        assert_eq!(
            c.language_for(Path::new("run"), "#!/usr/bin/env python3")
                .unwrap()
                .name,
            "python"
        );
        assert_eq!(
            c.language_for(Path::new("deploy"), "#!/bin/bash")
                .unwrap()
                .name,
            "bash"
        );
        assert_eq!(
            c.language_for(Path::new(".bashrc"), "").unwrap().name,
            "bash"
        );
        assert!(c.language_for(Path::new("x.unknownlang"), "").is_none());
        assert_eq!(
            c.language("python").unwrap().servers,
            ["pyright", "basedpyright", "pylsp"]
        );
        let pyright = c.server("pyright").unwrap();
        assert_eq!(pyright.install.as_ref().unwrap().npm, ["pyright"]);
        assert!(pyright.settings.is_some());
        assert!(c.server("bashls").unwrap().install.is_some());
        assert!(c.keys.len() > 50 && !c.docs.is_empty() && c.menus.len() >= 8);

        // User overrides via config.toml (inline server style still works).
        let mut c = c;
        c.merge_str(
            r#"
            [editor]
            font_size = 16.0
            [[languages]]
            name = "python"
            extensions = ["py"]
            server = { command = "pylsp" }
            [[languages]]
            name = "lua"
            extensions = ["lua"]
            comment = "--"
            servers = ["lua_ls"]
            [[servers]]
            name = "lua_ls"
            command = "lua-language-server"
            [servers.settings.Lua]
            diagnostics = { globals = ["vim"] }
            "#,
        )
        .unwrap();
        assert_eq!(c.editor.font_size, 16.0);
        assert_eq!(c.editor.tab_size, 4, "missing keys keep defaults");
        assert_eq!(c.language("python").unwrap().servers, ["python"]);
        assert_eq!(c.server("python").unwrap().command, "pylsp");
        assert_eq!(c.languages_using("lua_ls"), ["lua"]);
        assert!(c.merge_str("[[languages]]\nextensions = 3").is_err());
        c.merge_str(TEMPLATE).unwrap();
    }

    #[test]
    fn config_folder_files() {
        let d = std::env::temp_dir().join(format!("farsub-cfgdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("languages")).unwrap();
        std::fs::create_dir_all(d.join("servers")).unwrap();
        std::fs::write(
            d.join("languages/zig.toml"),
            "name = \"zig\"\nextensions = [\"zig\"]\ncomment = \"//\"\nservers = [\"zls\"]\n",
        )
        .unwrap();
        std::fs::write(d.join("servers/zls.toml"), "command = \"zls\"\n").unwrap();
        std::fs::write(
            d.join("keymap.toml"),
            "[[keys]]\nkeys = \"Cmd+K\"\ncommand = \"hover\"\ncontext = \"editor\"\n",
        )
        .unwrap();
        std::fs::write(
            d.join("menus.toml"),
            "[[menu]]\ntitle = \"Mine\"\nitems = [\"save\"]\n",
        )
        .unwrap();
        let c = Config::load_from(Some(d.join("config.toml")));
        assert!(c.error.is_none(), "{:?}", c.error);
        assert_eq!(
            c.language_for(Path::new("a.zig"), "").unwrap().servers,
            ["zls"]
        );
        assert_eq!(c.server("zls").unwrap().command, "zls");
        assert_eq!(c.keys.last().unwrap().command, "hover");
        assert_eq!(c.menus.len(), 1);
        std::fs::write(d.join("servers/bad.toml"), "command = 3\n").unwrap();
        assert!(
            Config::load_from(Some(d.join("config.toml")))
                .error
                .unwrap()
                .contains("bad.toml")
        );
    }

    #[test]
    fn default_keymap_reference_is_valid_toml() {
        let r = default_keymap_reference();
        let mut c = Config::default();
        c.keys.clear();
        c.merge_file("keymap.toml", &r).unwrap();
        assert!(!c.keys.is_empty());
        let mut t = Config::default();
        t.merge_file("keymap.toml", KEYMAP_TEMPLATE).unwrap();
    }
}
