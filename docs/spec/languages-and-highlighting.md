# Languages and highlighting

- Language: chosen from the languages config (extensions, file names, first-line
  patterns); the status-bar picker (languages by title, plus Plain Text) overrides it per
  file, and highlighting, comment token, indentation defaults and LSP server follow.
  The file name wins over the first line. Extensions are matched in any case
  (`README.MD`), but one in the same case wins (decided 2026-12-14): `.c`/`.h` are C,
  `.C`/`.H` C++, as Unix compilers treat them; on Windows names are in any case, so
  `.C` is C there. A file with no language from its name (no
  extension, or untitled) is detected by its shebang (`first_line` in the language file)
  when it opens. It is also detected as soon as a shebang naming a language is typed
  into its first line (decided 2026-11-22). A language picked by hand is never replaced
  this way.
- **Highlighting (tree-sitter):** 21 common grammars are compiled in (Bash, C, C++, CSS,
  Go, HTML, INI, Java, JavaScript, JSON, Lua, Make, Markdown, PHP, Python, Ruby, Rust,
  TOML, TSX, TypeScript, XML, YAML); the others are installed at runtime (below). Each buffer keeps a parser and
  syntax tree; every edit is reported to the tree (byte offsets + points) so re-parsing is
  incremental, and a long parse is spread over frames (the UI never waits more than the
  frame budget; highlighting catches up). Only the visible lines are highlighted, by
  running the grammar's highlight query over that byte range. Inner nodes win over outer
  ones; for the same node the earliest query pattern wins.
- Highlight queries are data: `runtime/queries/<grammar>/highlights.scm` (copied from the
  grammar crates, licenses in `runtime/queries/LICENSES.md`), overridable per grammar
  from a package or `~/.config/farsub/queries/<grammar>/highlights.scm`.
- **Which rule wins** (decided 2026-11-24): an inner node's color wins over the node
  around it; when several patterns color the same node, the **last** one in the query
  wins, as in tree-sitter's own highlighter. Queries list the general rule first
  (`(identifier) @variable`) and the specific ones after it (function names, parameters,
  JSX tags). FarSub used to let the first one win, which left function names, parameters
  and JSX tags uncolored in C, C++, C#, Java, JavaScript/TypeScript, Python, Ruby and
  others. The few bundled queries written the other way round (Go, Gleam, SCSS, Nix,
  JSON) were reordered, each with a `;; FarSub:` comment; Ruby's "every name that isn't a
  local variable is a method" rule is off, because FarSub doesn't track local variables.
  Queries taken from Neovim also work: `#lua-match?` is read as `#match?` (the Lua pattern
  turned into a regex), and `#has-parent?`, `#has-ancestor?` and their `not-` forms are
  checked. Other predicates (`#is-not? local`, `#set!`) are ignored, so their patterns
  always apply.
- Themes are TOML (`themes/*.toml`): `[editor]` colors (background, foreground,
  selection, line_highlight, gutter, guide, active_guide, caret, find_highlight,
  git_added, git_modified, git_deleted, bracket_match, and the
  [timer widget](timers.md) colors) and `[syntax]` styles
  per capture (`"#RRGGBB"` or `{ fg, bold, italic, underline }`), looked up from specific to
  general (`function.builtin` → `function`). Markup a theme doesn't style borrows a color
  every theme has (decided 2026-11-18): `markup.raw` (code) uses `string`, `markup.link`
  uses `constant`, `markup.heading` uses `keyword`, so Markdown shows its structure in
  every theme. Highlight queries use the `markup.*` names themes style, not
  nvim-treesitter's old `@text.*` ones (a test checks). 29 of the bundled themes were converted once
  from the color schemes FarSub used before. "Tsoding" was converted from the MIT-licensed
  [Tsoding Color Theme](https://github.com/JoaoAJMatos/Tsoding-Color-Theme) for VS Code;
  a theme taken from elsewhere carries its source and license notice in a comment at the
  top of its file.
- A language names its grammar with `grammar = "…"` (default: its name); `grammar = ""`
  means no tree-sitter grammar (the regex fallback below still applies). Languages with no
  tree-sitter grammar at all yet: AWK, BibTeX, Clojure, Crystal,
  .env, GraphQL, Just, LakeScript, LakeScript Template, LaTeX, Meson, Nim, Perl, Terraform, Typst, WGSL (a test keeps this
  list current, checks every recipe has a bundled query, and, for recipes whose source is
  on the machine (cargo registry or `FARSUB_GRAMMAR_SOURCES`), that the query compiles
  against the grammar).
- **Installable grammars** (decided 2026-11-14 to keep the binary small: ~33 MB instead
  of ~100 MB): a recipe `grammars/<name>.toml` (runtime/, the config folder, or a
  package's `grammars/`) names a grammar's source: `crate` + `version` on crates.io, or a
  local `source` folder; optional `path` (where `src/` is) and `symbol` (default
  `tree_sitter_<name>`). "Grammars: Install Grammar…" (Tools menu) or `--install-grammar`
  downloads the crate's source tarball and compiles `src/parser.c` (+ `scanner.c` /
  `scanner.cc`) into a shared library with the system C compiler, like Helix, into
  `<data>/grammars/<name>/`; it's checked to load and be accepted by the parser, then
  open files pick it up without a restart. "Grammars: Remove Grammar…" /
  `--uninstall-grammar` remove one; `--list-grammars` lists all with status.
- **Automatic:** with `auto_install` (default on), opening a file whose grammar is
  installable but missing installs it in the background (once per session per grammar;
  a failure is logged with its reason and the file keeps the regex fallback). Language servers
  are not (decided 2026-11-19): they install only from Tools › Language Servers (see
  [Language servers](language-servers.md)). With it off, FarSub says what's missing and
  the Tools menu installs it.
- **From this computer:** "Grammars: Install Grammar from File…/Folder…" (system file
  picker) or `--install-grammar PATH` compiles a grammar source folder or archive
  (`.zip`, `.tar.gz`, `.tgz`, `.tar`, `.crate`) holding `src/parser.c` (also in a
  subfolder). Its name comes from `tree-sitter.json`, else from the language function in
  `parser.c`; a language whose name (or `grammar`) matches uses it right away. Each install
  writes `<data>/grammars/<name>/grammar.toml` (name, symbol, library, source), so
  installed grammars load with or without a recipe.
- Needs a C compiler (Xcode Command Line Tools, gcc/clang, or Visual Studio Build Tools);
  without one the install fails with that advice. Libraries stay loaded for the session
  (an update loads as a new file, versioned by name).
- An installed grammar uses FarSub's bundled query (`runtime/queries/<name>/`), else the
  one from its source. Opening a file whose grammar is installable but missing shows it
  with the regex fallback and says once (status bar + console) how to install it.
- **Regex fallback** (decided 2026-11-14): whenever tree-sitter can't highlight a file (the
  language has no tree-sitter grammar, its grammar isn't installed yet or failed to
  compile, e.g. no C compiler, or its query doesn't load), it's highlighted with a
  regex grammar (syntect, which reads Sublime Text's `.sublime-syntax` format) instead
  of shown as plain text. Once the tree-sitter grammar is installed the file switches to it. The fallback grammars are
  two-face's set (bat's, ~220) plus `runtime/syntaxes/*.sublime-syntax` (Gleam, Just, KDL,
  LakeScript, LakeScript Template, Meson, Prisma), precompiled at build time and loaded only when a file first needs one
  (the release binary grew from 34 to 36 MB). A language's fallback is found by title,
  name, then file extension / file name; `fallback_syntax = "…"` (a grammar name) pins it,
  `""` turns it off. TextMate scopes become theme captures through `scopes.toml` (longest
  scope prefix wins; the innermost scope the theme styles wins; `""` falls through to the
  enclosing scope), overridable from a package or the config folder, so themes need
  nothing extra. Parsing goes top-down with state kept every 64 lines: an edit redoes from
  the edited line, work is capped per frame like tree-sitter's, and lines over 4,000 bytes
  aren't highlighted. A test checks every language without a built-in tree-sitter grammar
  has a fallback.
- **Choosing the highlighter** (decided 2026-11-18): a language file's `highlighter` is
  `"tree-sitter"` (the default: its tree-sitter grammar, the regex one while there's
  none) or `"regex"` (always the regex grammar, even with a tree-sitter one). The
  settings' `highlighter` map overrides it per language without copying the language
  file: `highlighter = { markdown = "tree-sitter" }`; open files switch when it's saved.
  Markdown defaults to `"regex"`: bat's Markdown grammar colors bold, italic, inline
  code, links and fenced code by its language, which tree-sitter would need injections
  for. PHP, HTML, Svelte and Vue default to `"regex"` too (decided 2026-11-25): their
  regex grammars color the CSS in `<style>` and the JavaScript in `<script>` (and PHP's
  the HTML around `<?php ?>`), which the tree-sitter ones leave plain without
  injections (`highlighter = { html = "tree-sitter" }` brings one back). Makefiles too:
  the regex grammar colors recipe lines as shell commands. Checked and left on
  tree-sitter, where the regex grammar does no better: XML/SVG (neither colors
  `<style>`/`<script>`), JavaScript tagged template strings (html, css, sql), Nix and YAML
  (shell in strings), Dockerfile `RUN` lines. Ruby's regex grammar colors SQL/HTML
  heredocs, but not worth Ruby's tree-sitter precision. Those cases are now covered by
  injections (below); PHP, HTML, Svelte, Vue and Makefiles stay on `"regex"` by default
  (decided 2026-11-27) because the user confirmed they look right and the regex CSS
  grammar colors values such as `red` that tree-sitter's CSS query leaves plain. Nothing
  else depends on the tree-sitter parse, so regex mode loses nothing but its precision.
  No per-file switch: the setting applies live.
- **Embedded code in tree-sitter** (injections; decided 2026-11-27): code in another
  language inside a file is parsed with that language's grammar and colored over the
  outer file's colors, up to three levels deep (PHP → HTML → CSS). A grammar's
  `queries/<grammar>/injections.scm` (overridable like `highlights.scm`) marks the code
  with `@injection.content` and names the language with an `@injection.language` capture
  (the node's text: a fence's `rust`, a heredoc's `SQL`, a `/* bash */` comment) or
  `(#set! injection.language "css")`. Like tree-sitter's own highlighter, a content
  node's children are left out unless `(#set! injection.include-children)`,
  `(#set! injection.combined)` reads all of a pattern's matches as one document, and
  `#offset!` moves the content's edges. The name is matched to a grammar's name, a
  language's name or one of its extensions, in any case (`js`, `sh`, `yml`, `svg`
  aliases). A language whose grammar isn't installed stays plain (it isn't installed for
  this). Only the visible lines' embedded code is parsed (combined code needs the whole
  file); it is kept while scrolling and parsed again after an edit. Bundled: HTML
  (`<script>`, `<style>`), PHP (the page as HTML, heredocs), JavaScript/TypeScript/TSX
  (templates tagged `html`, `css`, `sql`, `xml`, `svg`, `graphql`, `gql`, `markdown`,
  `md`), Make (recipes as shell), XML/SVG (`<style>`, `<script>`), Ruby (heredocs by
  name), YAML (`run:`, `script:`, `before_script:`, `after_script:` as shell), Markdown
  (fenced code, HTML blocks, front matter), Svelte and Vue (`<script>`, including
  `lang="ts"`, `<style>`, template expressions), Dockerfile (`RUN`/`CMD` shell form), Nix
  (build phases, `writeShellScript`, a language comment before `''…''`). Tests color
  each of these, the installable ones compiled from source.
- 37 recipes ship: Batch, C#, CMake, CUDA, Dart, Dockerfile, Elixir, Elm, Erlang, Fish,
  F#, Gleam, GLSL, Groovy, Haskell, Julia, KDL, Kotlin, Less, nginx, Nix, OCaml, Odin, PowerShell, Prisma,
  Protocol Buffers, R, Scala, SCSS, Solidity, SQL, Starlark, Svelte, Swift, Vim script,
  Vue, Zig. Compiling from source also covers grammars whose crates are too old to link
  in (Dockerfile, Svelte, Vue).
- Gradle: `.gradle` files are Groovy and `.gradle.kts` files are Kotlin. Groovy uses the
  `dekobon-tree-sitter-groovy` grammar (decided 2026-11-14: unlike the older
  `tree-sitter-groovy` crate it parses Groovy-specific syntax such as `?.`, `?:`, closures
  and command calls, and ships a highlight query); Kotlin uses `tree-sitter-kotlin` (fwcd,
  the one Helix and Neovim use; `tree-sitter-kotlin-ng` has no highlight query).
- Large files: typing re-parses incrementally (about 7 ms per keystroke in a realistic
  200k-line file); one giant function/block parses slower, capped by the frame budget.
- Built-in languages (`runtime/languages/`, ~75): each gives file extensions / file names
  / shebang detection, line-comment token, indentation defaults, grammar, and servers.
  Invariants (enforced by tests): no two built-in languages claim the same extension or
  file name, every named grammar exists, and every listed
  server exists.
- **Toggle Comment in block-comment languages** (decided 2026-11-24): a language with no
  line comment can give `block_comment = ["<!--", "-->"]`; Toggle Comment then wraps each
  non-empty selected line (`<!-- line -->`, the opening marker at the lines' smallest
  indentation, the closing one after the last non-space character) and unwraps them when
  every line already is. Blank lines are left alone. HTML, XML, Markdown, Svelte and Vue
  use `<!-- -->`, CSS `/* */`, OCaml `(* *)`. A language with a line comment always uses
  that. In a language with `<!-- -->` comments, lines inside a `<script>` use `//` and
  lines inside a `<style>` `/* */` (decided 2026-11-27), going by the tags on the lines
  above the selection. JSON has no comments, so it does nothing there; JSON with
  Comments (`jsonc`: `.jsonc`, `.json5`, `tsconfig.json`, `jsconfig.json`,
  `devcontainer.json`, `.babelrc`, `.eslintrc`) uses `//`.
- **LakeScript** (`.lks`, `#!…lks` scripts; decided 2026-11-18, temporary until it has a
  tree-sitter grammar): a built-in language with a bundled regex grammar
  (`runtime/syntaxes/LakeScript.sublime-syntax`) following LakeScript 0.10's lexical
  syntax (updated 2026-11-21: `assert`, `NetworkError`, `AssertionError`):
  - Names: `$variables` (also `Self::$count`), `@field`, `@method()`, a lone `@` and
    `@super`, calls and declarations (`bool empty?(…)`, `pub static Point origin()`),
    PascalCase types, `IName` interfaces, `Enum::VALUE` enum values, `module::` members.
  - Keywords, built-in types (`string`, `number`, `command`, `never`, `bytes`, `type`…), built-in interfaces and
    exceptions (`IMul`, `ValueError`…). Contextual words are keywords only where they
    mean something: `extends`, `implement`, `override`, `static`, `new(` and `Self` in
    class / interface / enum bodies; `command Name {`, `subcommand`, `optional`, `flag`
    and `count` (inside `flag(…)`) in command declarations (`command` elsewhere is the
    type); `as` in `use` lines, whose paths are modules and whose PascalCase last part
    is a type.
  - `//`, `/* */` and `///` doc comments (the `comment.documentation` color).
  - Literals: `'…'` and `"…"` (single-line), `"""…"""`, raw `r"…"` / `r#"…"#`, `f"…"`
    with `{…}` interpolation (`{{` / `}}` literal), `%x"…"` commands (interpolated, may
    span lines), `%r"…"imsx` regexes (only `\"` is an escape), `%b"…"` bytes (one line, `\xFF`
    escapes), `%w[…]` word lists,
    numbers (hex, octal, binary, `_`), named arguments (`name: value`). LakeScript 0.10
    dropped symbols (`:name`, `%i[…]`, the `symbol` type), so a `:` before a name is just
    `:` (updated 2026-11-24).
  - Test operators (`-f`, `-like`, `-notin`…: a `-` directly followed by the word) and
    the other operators. Postfix `!` (non-null assertion, right after a value with no
    space: `$x!`, `$list[0]!`, `@part2!`) is an operator like prefix `!`; `$x!=null` is
    still `!=`. `!==` doesn't exist in LakeScript and is scoped as an error (plain in
    themes without an error color); `$a! == $b` is the valid form (added 2026-11-22,
    with the `never` return type).

  Toggle Comment uses `//`; indentation 4 spaces.
- **LakeScript templates** (`.elks`, "embedded LakeScript", like `.erb`; decided
  2026-11-21): LakeScript 0.8.0's `std/template` files have no extension of their own
  and share `{{ }}` with Jinja and Handlebars, so FarSub doesn't guess from `.html`;
  `page.elks` or `page.html.elks` is a template, and View › Set Syntax › LakeScript
  Template works on any file. The grammar
  (`runtime/syntaxes/LakeScript Template.sublime-syntax`) is HTML with every `{{ … }}`
  highlighted as LakeScript, including inside attribute values; `endfor` / `endif` /
  `endwhile` are keywords, `{{ // … }}` is a comment up to the first `}}`, and map
  braces inside a tag don't close it. Indentation 2 spaces.
