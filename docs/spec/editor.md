# Editor

- **Settings** (Preferences: Settings, Cmd+,): a **window of its own**
  (decided 2026-11-15; another FarSub process, `--settings`, with the same config and data
  folders) with two panes. On the left, `Default Settings.toml`: read-only, every setting
  with its default and an explanation, regenerated from the running version. On the
  right, your settings file, focused. A new user file starts nearly empty;
  you copy over only what you change. Saving applies it in every window: each FarSub
  window checks the settings file about once a second and reloads it when it changes
  (unless it has the file open with unsaved edits). Closing either pane closes both (the
  other only if it has no unsaved changes) and then the window.
- **Key Bindings** (Preferences: Key Bindings, decided 2026-11-18): the same kind of
  window (`--keymap`). Left, `Default Key Bindings.toml`: read-only, every command id you
  can bind with its name, then the built-in keymap as it is. Right, your `keymap.toml`
  (next to the settings file), created with a commented example if missing. Your
  bindings are added to the defaults; one for the same keys replaces it. Saving applies
  it; every window also checks `keymap.toml` about once a second, like the settings file.
  Running Settings or Key Bindings inside that window opens the other pair there too;
  the window closes when the last pair does. Project › Edit Project is the same kind of
  window for a project file (see [Projects](projects.md)).
- **Config folder** ("Preferences: Open FarSub's Config Folder", File › Open Config
  Folder, decided 2026-11-19): opens the folder that holds `config.toml` (`keymap.toml`,
  `languages/`, `servers/`, `grammars/`, `queries/`, `themes/`; where a custom language's
  `languages/<name>.toml` goes) as a folder in a **new window**, like `farsub <folder>`
  with the same `--config` / `--data-dir`, so the current window's project is untouched.
  It's the settings file's folder (`--config` / `FARSUB_CONFIG`), else the standard place
  below; created first if missing. The status bar shows its path.
- With taplo installed (Tools › Language Servers), these files are checked against FarSub's schemas: a misspelled setting or an
  unknown command id is an error, keys complete, and hovering one explains it (see
  [Language servers](language-servers.md)).
- **Config folder created on first start** (decided 2026-11-15): if the settings file
  doesn't exist, FarSub creates its folder and a starter `config.toml`, so a new user always
  has one to open. Standard places per platform: `%APPDATA%\farsub` on Windows (data in
  `%LOCALAPPDATA%\farsub`), `$XDG_CONFIG_HOME/farsub` or `~/.config/farsub` elsewhere (data
  in `$XDG_DATA_HOME/farsub` or `~/.local/share/farsub`). Windows has no `$HOME` by
  default; `~` means `%USERPROFILE%` there. `FARSUB_CONFIG` / `FARSUB_DATA` override them.
- **Font** (`font_face`, default `""` = the built-in Hack):
  any installed font family. Preferences › Font… ("Preferences: Select Font") lists the
  installed fonts, monospaced ones first; moving through the list previews each in the
  editor, Enter keeps it and **writes `font_face` into your settings file** (no editing
  by hand), Esc goes back. It applies to monospace text (the editor, input boxes); the
  built-in font fills in characters the chosen one lacks. Fonts egui can't draw (no
  glyph outlines, like macOS's bitmap-only "GB18030 Bitmap", whose line height comes
  out as NaN and crashed the editor) aren't listed; a `font_face` naming one, or a font
  that isn't installed, falls back to the built-in one with a message. **Not the system
  font dialog** (decided 2026-11-15): macOS's font panel is a floating panel that reports
  through the window's responder chain, which egui/winit doesn't expose; Linux has no
  font chooser portal (only GTK's own dialog); only Windows' ChooseFont would be easy,
  and a picker on one platform only goes against the same-everywhere principle. The
  list also previews live in the editor, which the native panels don't.
- **UI font** (`ui_font`, default `""` = the system's own interface font): the font of
  everything that isn't monospace (sidebar, menus, tabs, panels, palettes, the Markdown
  preview). Preferences › UI Font… ("Preferences: Select UI Font") is the same picker as
  Font…, writing `ui_font`; its first row is "System (name)". The system's font is the
  first installed of: macOS "System Font" (San Francisco), then Helvetica Neue; Windows
  Segoe UI; Linux Cantarell, Ubuntu, Noto Sans, DejaVu Sans, Liberation Sans. None found
  means egui's built-in font (decided 2026-12-13: the built-in one has no bold, and the
  system's fonts all do). Its **bold face** is loaded alongside, as the font family
  `bold`, for bold text: a separate bold face when the family has one (Helvetica Neue,
  Segoe UI), else the regular face at weight 700 when it is a variable font with a
  weight axis (San Francisco). Variable fonts also get their optical size set to text
  size (San Francisco's default is a display size). A family with neither has no bold.
  Select Color Theme now also keeps the chosen theme in the settings file.
- **Trailing spaces on blank lines** (`trim_automatic_white_space`, default off since
  2026-12-18: blank lines keep their indentation, so going back to one puts the caret at
  its level; it was on before):
  Enter on a line holding only indentation empties that line (the new line
  still gets the indentation), so blank lines between blocks don't keep spaces. Moving
  the cursor off such a line without pressing Enter leaves it as it is.
- **Smart indentation** (`smart_indent`, default on; decided 2026-12-18: the caret is
  always at the right level, but whole blocks are never reformatted as you type). Enter takes the new line's indentation from the code's
  structure, not from the line above (src/indent.rs reads the text before the caret as
  tokens, skipping comments and strings, and matches its brackets):
  - after an opening bracket: one level in from the line its statement starts on (so a
    condition split over lines still indents its block from the `if`);
  - after a braceless `if (…)`, `for (…)`, `while (…)`, `foreach`/`using`/`lock (…)`,
    `else` or `do`: one level in; after the statement that ends it, back to the header's
    level (nested ones back to the outermost), as after any finished statement: the
    level of the line it started on. Brace blocks keep their own level, even when it
    isn't one unit;
  - after a line ending in an operator (`=`, `+`, `-`, `*`, `/`, `%`, `&&`, `||`, `=>`,
    `->`; not `++`, `--`, `.*`): one level in; on a line starting with an operator or `.`
    (a method chain): that line's level;
  - after `case …:` / `default:` (and C++ `public:` etc.): one level in. Commas end the
    items of a brace block (match arms, enum variants, object members);
  - Enter in a comment or string keeps the line's indentation; Enter in the line's
    indentation (nothing before the caret) works as before. Text after the caret moves
    down without its leading spaces, and a closing bracket there lines up with its
    opener's line.
  Typing lines up: a `}`, `)` or `]` first on its line goes to the level of its opener's
  statement; a `{` alone on a line (braces on their own line) to its statement's;
  `case …:` / `default:` to the other cases' level (the first one is one level in from
  the switch, or at the switch's level in Go and Swift). Each is one undo step with
  the keystroke. Insert Line After (Cmd+Enter) indents its new line as Enter at the end
  of the current line would (on a signature line: the body's level), Insert Line Before
  as Enter at the end of the line above (added 2026-12-18).
  **Tab** with the caret in a line's indentation (column 0, an empty line, before its
  first character) moves the line straight to the level it belongs at, when it is less
  indented than that: where Enter at the end of the line above would put it, or for a
  line starting with `}`/`)`/`]`, `{` or `case …:`, where typing that would. At or past
  that level, Tab adds one level as before; Tab never takes indentation away. Not in
  Python or Starlark (decided 2026-12-18): a line after a block may belong in it or after
  it, which only the writer knows, so Tab stays one level per press there.
  **Blank lines** emptied by `trim_automatic_white_space` (Enter twice leaves the first
  one empty) act as if they held their indentation: typing a character there first moves
  the line to the level it belongs at (as Tab would), and Enter there starts the new line
  at that level. Not in Python (same reason as Tab), not for a C-family `#` (directives
  stay at column 0); one undo step with the keystroke (added 2026-12-18).
  **Move Line Up / Down** (Alt+Up/Down; Ctrl+Shift+Up/Down off macOS) re-indents the
  moved lines at each step to the level their first non-blank line belongs at where it
  lands (the Tab rule), shifting the block together so its lines keep their indentation
  relative to each other; blank lines are left alone. Only the moved lines change: the
  line they swap with keeps its indentation (decided 2026-12-18), which makes a move
  reversible: moving a line there and back always gives the file back as it was (a test
  checks every line, distance and direction in sample files). Not in Python (the Tab
  reason); with the caret and selection following their text.
  Python (and Starlark): `:` opens a block; `return`, `pass`, `break`, `continue`,
  `raise` close one; inside brackets or after a `\` continuation, one level in from the
  statement; and `else:`, `elif …:`, `except …:`, `finally:` line up with their `if`,
  `for`, `while` or `try` when the colon is typed.
  Languages: C, C++, CUDA, GLSL, C#, Java, JavaScript, JSX, TypeScript, TSX, PHP, Dart,
  Groovy, Kotlin, Scala, Solidity, Zig, LakeScript (braceless bodies too); Rust, Go, Swift, WGSL,
  Odin, Protobuf, Prisma, KDL, JSON, JSONC, CSS, SCSS, Less, Terraform, GraphQL
  (brackets, statements, continuations); Python, Starlark. Others keep the plain rule:
  the line's indentation, one level more after `{`, `(`, `[`. Not handled: Ruby/Lua/
  shell-style `end` blocks, HTML/XML, YAML.

- **Mouse selection** (decided 2026-11-18, as in VS Code): the caret goes
  where the button went down, so a drag can start on a line's first character. Double-
  click and drag extends by whole words, triple-click and drag by whole lines, always
  keeping the word or line first clicked (also when dragging backwards). Clicks are
  counted on the press (within 0.5 s and a few pixels of the last one). Dragging past
  the top or bottom of the pane, also outside the window, keeps selecting and scrolls
  toward the pointer, faster the further away it is, until the button is released.
- Mouse pointer: I-beam over text, normal arrow over selected text, arrow over
  the gutter.
- Indentation: detected per file on open (tabs vs spaces; space width from the most common
  indentation change between lines; a file indented with N spaces gets tab width N). The
  Indentation menu offers spaces/tabs, tab width 1–8, guess from buffer, convert to
  spaces/tabs (one undo step). Manual choices are remembered per file in the workspace.
- **`.editorconfig`** (decided 2026-12-12; read with the `ec4rs` crate, which follows the
  EditorConfig spec: files found walking up from the file, `root = true`, globs, the
  nearer file winning). Read when a file is opened or gets a new name (Save As), and for
  every open file when a `.editorconfig` is saved in FarSub (edited elsewhere: files
  opened afterwards). Keys:
  - `indent_style`, `indent_size`, `tab_width`: win over detection and the language's
    defaults; a choice from the Indentation menu still wins over them.
  - `end_of_line` (`lf`, `crlf`): the line breaks written on save (`cr` is ignored).
  - `charset`: the encoding of a file that doesn't exist yet. A file on disk keeps the
    encoding it's in (it's never converted silently).
  - `trim_trailing_whitespace`, `insert_final_newline`: see saving below.
  - `max_line_length` and others are ignored.
- **Tidying on save**: `trim_trailing_whitespace` removes spaces and tabs at line ends,
  `insert_final_newline` ends a non-empty file with a line break. Both off by default in
  `[editor]`; `.editorconfig` wins for the files it covers. Done as one undoable edit just
  before writing (after format on save), keeping the caret where it was.
- Indentation guides at every level; the block around the cursor is highlighted.
  `indent_guides = false` disables them.
- **Git change marks** (decided 2026-12-12), beside the line numbers: a green bar for
  lines added since the last commit (HEAD), a blue bar for changed lines, a red wedge
  between lines where committed ones were deleted. They follow typing (unsaved edits
  count). The committed text is read with `git show HEAD:./<file>` in the background for
  the files on screen, and read again when the folder watcher reports changes (a save, a
  commit, a checkout), at most once a second. Untracked files and files outside a
  repository have none; a file added to the index but never committed is all green.
  **Git: Next Change / Previous Change** (Goto menu, command palette; no default keys)
  move to the next / previous changed run, wrapping around, and say "Change 2 of 5".
  `git_gutter = false` turns it off. Theme colors: `git_added`, `git_modified`,
  `git_deleted`.
- **Matching brackets** (decided 2026-12-12): with one caret and nothing selected, a
  `(`, `[` or `{` (or its closing one) right after the caret, else right before it, and
  its partner are boxed. With a tree-sitter grammar, pairs come from the syntax tree, so a
  bracket inside a string or comment pairs with nothing and doesn't throw others off;
  otherwise (and in grammars that keep brackets inside bigger tokens) brackets are counted.
  An unmatched bracket shows nothing. `match_brackets = false` turns it off. Theme color:
  `bracket_match`.
- Caret: width = 1 + `caret_extra_width`; it reaches
  `caret_extra_top` px above and `caret_extra_bottom` px below the line. Defaults 1.5 / 1 /
  1: a little thicker than a hairline and a little taller than the line.
- Caret animation `caret_style`: `"smooth"` (default: fades out and back in
  once per second), `"blink"` (hard on/off, 0.5 s each) or `"solid"`. It stays solid for
  0.5 s after every move or edit, and only animates while the window has focus (no
  background repaints). The smooth fade redraws at ~30 fps (it used to ask for 60), which
  halves idle redraws while the window is focused.
- Goto Symbol (Cmd+R) lists symbol **names only**: `add`, `Point`,
  `impl Debug for Point<T>`, Markdown headings without `#`. The kind (fn, struct, class…)
  is shown dimmed on the right, and (decided 2026-11-18) as its Codicon before the name,
  the same icons as completion, for symbols from a language server (Goto Symbol and
  Goto Symbol in Project); signatures never appear. Nested symbols are indented, icon
  included.
  Results come from the language server when one is attached, otherwise from a built-in
  scan of declaration keywords.
  It opens on the symbol the cursor is in (decided 2026-12-17): with a language server,
  the innermost symbol whose range holds the cursor (between symbols, the one that ended
  last above it); with the built-in scan, the last symbol starting at or above the
  cursor. Opening it doesn't move the cursor; typing filters from the top as before. In
  a PDF tab it lists the PDF's outline (see [PDF tabs](pdf.md)).
- **Word wrap** (`word_wrap`, default **on**): long lines wrap at the pane width, breaking
  after spaces when possible (mid-word otherwise). Continuation rows are indented like
  the line; the line number and diagnostic dot show
  on the first row only; indent guides run through all rows. Up/Down move by visual
  rows, keeping the visual column; Home/End and Page Up/Down still work on whole lines.
  Clicking past the end of a wrapped row puts the caret at that row's end. No horizontal
  scrolling while wrapping. View › Word Wrap / "View: Toggle Word Wrap" (Alt+Z) toggles
  it per file, remembered in the workspace. The default is on everywhere,
  code included, not only for prose (Markdown, plain text).
- **Files deleted on disk** while open (checked about once a second while the window is
  in use, and when it regains focus; the check runs in a background thread, so a slow
  network drive doesn't freeze the window, and a result for a file that was saved or
  renamed meanwhile is dropped): the tab shows a red "(deleted)", the window title
  says "(deleted)", the status bar says so once, and the sidebar stops listing it. The
  buffer keeps its contents and counts as unsaved, so hot exit keeps them
  across restarts. Closing it asks "…no longer exists on disk. Close it and lose its
  contents?". Saving recreates the file (and its folder). If the file reappears, the
  "(deleted)" mark goes away.
- **Files changed on disk** by another program (same check; decided 2026-11-14):
  an unedited buffer reloads in place as one undoable edit (only the changed
  part is replaced, so the cursor and view stay put), and the status bar says so. A buffer
  with unsaved edits asks "…changed on disk… Reload it and lose them? (y/n)", once per
  change; "n" keeps the edits. Saving over a file that changed since it was read asks
  "Overwrite it with this version?" first. Touching a file without changing its text does
  nothing. "File: Revert File" reloads from disk on demand (undoable).
- **File: Fill From URL…** (command palette; decided 2026-12-11) asks for a URL (no
  scheme means https), sends a GET request in the background and replaces the current
  file's text with the response, as one undoable edit (the file is left unsaved). A file
  that isn't empty asks first: "<name> isn't empty. Replace its contents with <url>?
  (y/n)". HTTP errors, responses over 50 MB and binary responses leave the file alone and
  say why in the status bar. Not in read-only files or view tabs.
- **Encodings** (decided 2026-11-14): files open in their own encoding and save back in it,
  byte for byte. A byte-order mark wins (UTF-8, UTF-16 LE/BE; the BOM is kept); valid UTF-8
  is UTF-8; anything else is guessed with `chardetng` (Firefox's detector: Windows-1252 /
  Latin-1, Shift_JIS, GBK, KOI8-R…). A NUL byte without a UTF-16 BOM means binary (not
  opened; PDFs open in a [PDF tab](pdf.md)). A file that isn't plain UTF-8 says so when opened and shows its encoding in the
  status bar (click it, or "File: Convert to UTF-8", to save it as UTF-8 from then on).
  Text the encoding can't hold is never written as substitutes: Save refuses, naming the
  characters, and the file is left alone. Hot exit restores unsaved edits with the file's
  encoding.
- **Crash-safe saving** (decided 2026-11-14): Save writes a temporary file next to the
  original, flushes it to disk and renames it over the original (keeping its
  permissions), so a crash or a full disk never leaves a half-written file. Exceptions,
  written in place instead: symlinks (the link would be replaced by a file), files with
  several hard links (they'd stop sharing the file), and folders where a new file can't be
  created. It's always on; there's no setting for it.
- Current-line highlight is **off by default** (`highlight_current_line = true` turns it
  on).
- Mouse hover (LSP): resting the pointer on a symbol for 500 ms shows the server's hover
  info; diagnostics under the pointer are listed on top in their severity color. Works
  without a server for diagnostics alone. The popup closes when the pointer leaves both the
  word and the popup, on typing, or on Esc. Cmd+I shows the same at the cursor.
- **The hover popup's text** (decided 2026-12-20): the server's Markdown is drawn as in
  the Markdown preview (headings, bold, lists, inline code, links), and its code blocks
  (a signature, an example) are highlighted with the editor's theme, as the language
  the block names (```` ```java ````, or code the server marks as Java), else as the
  file's. It's at most 60% of the editor tall; a longer text scrolls inside it with the
  wheel (the editor under it doesn't scroll), and its text can be selected. It goes
  above the symbol when it fits there, else below.
- Right-click moves the cursor to the click (unless it lands inside the selection, which is
  kept) and opens the editor context menu.

## Big files and long lines

Checked on 2026-12-19 with stress tests (`src/tests/stress.rs`, run by hand in a release
build) on a 63 MB log, a 2 MB minified bundle that is a single line, 16 MB of JSON, a
100,000-line Java file and a binary file:
- Files open in well under a second and stay editable, with no size limit and no
  read-only mode. Typing, moving, undo, Find and Save stay under about 25 ms a step in
  each, also with word wrap on.
- Lines longer than 20,000 bytes aren't syntax highlighted (tree-sitter and the regex
  fallback alike); the rest of the file still is.
- Find measures match columns in one pass along the line, word-wrapped rows of a line are
  kept until its text, the tab size or the width changes, and a wrapped row is drawn from
  its own start, so very long lines cost about the same as short ones.
- Binary files (a NUL byte in the first 8 KB, not UTF-16) aren't opened: the status bar
  says "Binary file — not opening".
- Memory: a big file's syntax tree takes far more memory than its text (about 500 MB for
  the 16 MB JSON file). Opening and closing it again levels off rather than growing.
- Terminals keep 5,000 lines of history each, so a terminal printing millions of lines
  stays at the same memory and the editor stays responsive meanwhile.

## Scrollbars

- Every editor pane has a vertical scrollbar on the right: thin, wider on hover.
  Drag the thumb, or click the track to jump there. Errors/warnings are marked
  along it in their colors. The text area leaves room for it.
- A horizontal scrollbar appears under the text when a line is wider than the pane (only
  with word wrap off). The vertical scrollbar works in whole lines.
- **Smooth scrolling:** the mouse wheel and trackpad scroll the editor and the sidebar by
  pixels (rows can be partly visible at the top), and the scrollbar thumb moves
  continuously. Moving the cursor, Goto and Page Up/Down still snap to whole lines.
- Scrolling stops hard at the ends: the furthest down is the last line at the top of the
  pane, with no partial row past it (it used to slide a bit further and snap back).
  Sideways, wheel / trackpad scrolling keeps fractions of a column (slow swipes move) and
  stops once the end of the widest line is in view.
- Each file keeps its own scroll position: switching tabs (or to another group) shows a
  file where it was left, even when it was scrolled away from its cursor. Only moving
  the cursor (typing, keys, Goto) scrolls the view to it.
- Scrollbars only scroll; the cursor doesn't move. The mouse wheel scrolls anywhere over
  the pane, including over the scrollbars.
- **Paths on Windows** (decided 2026-11-24): file, folder and project paths are resolved
  to their real location without Windows' `\\?\` "verbatim" prefix (`C:\…`, not
  `\\?\C:\…`), so titles, terminals' start folders (PowerShell showed
  `Microsoft.PowerShell.Core\FileSystem::\\?\C:\…`) and paths sent to language servers
  are the usual form. Paths too long for it keep the prefix.
