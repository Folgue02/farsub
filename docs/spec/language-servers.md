# Language servers

- nvim-lspconfig-style server files (`servers/*.toml`) and languages listing servers in
  preference order; the first installed (by FarSub, or on PATH) is used.
- Mason-like manager (Tools → Language Servers): install via npm / pip venv / cargo / go /
  GitHub release / download URL / install commands / script into the data folder; status,
  logs, update, uninstall. Placeholders `${install_dir}`, `${root}`, `${root_id}` (a short
  per-project id), `${home}` in server args/env/settings/initialization options.
- **Goal: as few manual installs as possible** (decided 2026-11-15). Built-in servers
  (~46), installable from the manager on macOS, Linux and Windows. **Never installed
  just because a file opened** (decided 2026-11-19: a server is a big download and a
  program that runs; the user decides): opening a file whose server is missing says
  which ones Tools › Language Servers can install. `auto_install` is for grammars only.
  On Windows, servers and every other helper program (install steps, git, the grammar
  compiler, timer commands) start without a console window of their own.
  Built-in servers:
  - npm (needs Node.js): pyright, basedpyright, ts_ls (`typescript@5`, since TypeScript
    7 has no `tsserver`), bashls, yamlls, jsonls / cssls / html_ls
    (vscode-langservers-extracted), dockerls, intelephense, svelte, elmls, vimls,
    prismals.
  - pip (needs Python): pylsp, cmake_ls. go (needs Go): gopls.
  - GitHub release binaries: taplo (its npm build has no language server; an older npm
    install of a server whose recipe dropped npm counts as not installed, so it's
    installed again), rust_analyzer, clangd, lua_ls, marksman, zls, texlab,
    tinymist, clojure_lsp, gleam, ols, nimlangserver (needs Nim), elixir_ls (needs
    Elixir), kotlin_language_server (needs Java; fwcd's, which fails to start on Java 22+).
  - Direct downloads: jdtls (eclipse.org's latest build, needs Java 21+), terraformls
    (releases.hashicorp.com), kotlin_lsp (JetBrains' Kotlin server, from its VS Code
    package; brings its own Java runtime, ~370 MB; Kotlin's first choice).
  - Install commands: metals (Coursier, downloaded first; needs Java), ruby_lsp and
    solargraph (`gem`, into FarSub's folder; need Ruby), csharp_ls (`dotnet tool`; needs
    the .NET SDK), r_language_server (the R package into FarSub's folder; needs R).
  - On PATH only, because they're tied to a toolchain you already have: sourcekit_lsp
    (Xcode / Swift), dartls (Dart / Flutter SDK), hls (ghcup, matches your GHC), ocamllsp
    (opam, matches your switch), erlang_ls (builds per Erlang/OTP version), nil_ls and
    nixd (Nix), lks_lsp (`lks-lsp`, LakeScript's toolchain; finds its ferry.toml project
    itself). Their descriptions say how to get them.
- Recipe parts (in `[install]`), besides the sources: `needs = ["java"]` + `needs_hint`
  (checked before downloading: "`java` not found — install a JDK 21 or newer…"),
  `bin_windows` (when the executable isn't `<bin>.exe`, e.g. a `.bat`), `[install.url]
  assets` (download URLs keyed like the GitHub assets; `all` fits every platform; `.zip`,
  `.vsix`, `.tar.gz`, `.tar.xz`, `.gz`), `[[install.run]]` commands run without a shell (so
  they work the same on Windows) with `{dir}` / `{dir/}` for the install folder, and
  `[install.wrapper]`: FarSub writes a launcher (`launch-<bin>`, a `.cmd` on Windows) that
  runs a program with fixed arguments and environment (`{dir}`, `{os}` = mac/linux/win,
  `{arm}`, `*` globs resolved at install time, `{root_id}` filled in per project when the
  server starts). Java servers and jdtls start through one, so no Python is needed.
  `[[install.files]]` downloads single files as they are into the install folder (`url`,
  `path`, which must stay inside it), before the launcher is written.
- `revision` in `[install]`: raised when a recipe gains something an existing install
  lacks. The install marker records the revision it was made with, and an install from an
  older revision counts as not installed, so the server is offered for installing again
  (and `auto_install` reinstalls it). Recipes that never changed are revision 0, and older
  markers without a revision still count for them.
- jdtls starts with Lombok's agent (`-javaagent:{dir}/lombok.jar`, downloaded from
  projectlombok.org at install, revision 1). Without it, every getter, builder and
  constructor Lombok generates shows as an error in projects that use Lombok (most Spring
  Boot projects; checked on a Maven and a Gradle Spring Boot 4.2 project). It does nothing
  in projects without Lombok.
- Finding programs on Windows: commands are looked up with the executable extensions
  (`PATHEXT`: `.exe`, `.cmd`, `.bat`…), so `npm`, `java` or a server installed by hand
  are found; also in `%APPDATA%\npm`, Scoop's shims, `~/.dotnet/tools`, and (everywhere)
  mise / asdf shims.
- Root markers may be globs (`*.csproj`, `*.cabal`): a directory matches when any of its
  entries matches.
- Any server with a source that works on this OS/CPU can be installed from the manager. A
  recipe with nothing for this platform shows as "not installed" (no install action), and
  installing it explains why.
- GitHub release source (`[install.github]`, like Mason's): `repo`, optional `tag` (latest
  by default), and `assets` globs keyed `"<os>-<arch>"` or `"<os>"` (os: macos, linux,
  windows; arch: x86_64, aarch64). The download, `.zip` / `.tar.gz` / `.tar.xz` / `.gz` extraction and
  executable lookup all happen inside FarSub, so they don't depend on `curl`, `tar` or `sh`
  and work the same on Windows. `GITHUB_TOKEN` is used if set (API rate limit).
- LSP Info (Cmd+Alt+I / status bar): this file's language/syntax, configured servers and
  their status, attached server details (command, root, pid, sync, capabilities, stderr),
  all running servers; `i` install, `r` restart, `s` manager.
- **Diagnostic in the status bar**: with the caret on a diagnostic (inside its range, or
  just at its end), the status bar shows it on one line as "error: …" / "warning: …",
  colored by severity; elsewhere on a line with diagnostics, the line's most severe one.
  A status message (shown for a few seconds, such as Save's) takes the place first,
  but only until the caret moves (decided 2026-12-05): moving onto a diagnostic shows
  the diagnostic instead, and the message doesn't come back; moving where there's none
  leaves the message until it times out.
- A server that fails `initialize` is shown as failed with its reason (never stuck on
  "starting").
- **Code actions** (decided 2026-11-15; Cmd+. / Ctrl+., LSP › Code Actions, or the
  editor's right-click menu): asks the server what it can do at the cursor or selection,
  sending the diagnostics on those lines so it can offer their quick fixes. The actions
  are listed like Goto Anything, the server's preferred fix first, with their kind
  (quickfix, refactor…) on the right; disabled ones are left out. Choosing one applies
  its edits (in any file) and runs its command. An action the server sends without its
  edit is resolved first (`codeAction/resolve`). After the server's actions come the
  editor's own for the symbol at the cursor (decided 2026-11-18, like VS Code's context
  menu): Rename Symbol, Goto Definition, Find References, Show Hover Info and Format
  Document, each with its shortcut on the right, only those the server supports. A server
  without code actions shows just those. "No code actions here" when there's nothing at
  all. A diagnostic often sits on the token after the mistake (clangd puts a missing `;`
  on the next line), so the cursor goes on the squiggle.
- **Sources that aren't files** (decided 2026-12-19): some servers answer Goto
  Definition with an address of their own (jdtls: `jdt://` for a class in a library jar)
  and send its text on request. A server file's `[contents]` maps such a scheme to that
  request (`jdt = "java/classFileContents"`, sent `{"uri": …}`; jdtls also needs
  `extendedClientCapabilities.classFileContentsSupport` in its initialization options).
  The text opens in a read-only tab named after the class, highlighted as the server's
  language, with the caret on the definition; going there again reuses the tab. Hover
  and definitions inside that tab aren't asked for (it isn't a file the server has
  open). Not kept between sessions.
- **Edits that create, rename or delete files** (decided 2026-12-19): a server's edit
  (Rename Symbol, a code action, `workspace/applyEdit`) is applied step by step in its
  order. Text edits go into the files' tabs (opened as needed, left unsaved, as before);
  files are created, renamed (their open tabs follow) or moved to the Trash. Renaming a
  Java class with Rename Symbol now renames its file too, as jdtls asks.
- **Moving and renaming files updates the code** (decided 2026-12-19), with the
  protocol's file operations, so nothing is specific to a language: a server lists the
  files and folders it wants to hear about (`workspace.fileOperations`). Before a rename
  or move in the sidebar (`r`, or cut and paste), each running server whose list matches
  is asked what else has to change (`workspace/willRenameFiles`); jdtls answers with the
  package line and every import (and renaming the file renames the class), the
  TypeScript server with import paths, rust-analyzer with `mod` lines. If the answers
  change any code, FarSub asks "Moving Note.java changes code in 4 files. Update them?":
  Y / Enter moves and applies the edits (left unsaved, like Rename Symbol), N just moves,
  Esc cancels and moves nothing. Without changes it just moves. Afterwards the servers
  that asked are told (`workspace/didRenameFiles`). Destination folders that don't exist
  yet are made first and announced (`workspace/didChangeWatchedFiles`), and the servers
  are asked a second later, since jdtls only plans a move into a package it knows;
  Esc removes those folders again. A server that doesn't answer in 5 seconds is skipped
  ("references weren't updated"). Limits: only servers already running take part (open
  a file of that language first); moves made outside FarSub (a terminal, Finder) aren't
  refactored; undo works per open file, like Rename Symbol.
- **Signature help** (decided 2026-11-24), for any server with `signatureHelpProvider`:
  typing one of its trigger characters (usually `(` and `,`) shows the signature of the
  call the caret is in, in a small popup above the caret (below it when there's no room,
  with the completion list under it). The active parameter is underlined in the accent
  color; under the signature come that parameter's documentation, then the function's.
  "2/3" on the right when the server offers several signatures (the active one is shown;
  there's no cycling). The call is the innermost `(` before the caret that isn't closed
  (looking up to 50 lines back), so the popup closes on the `)` that closes it, when the
  caret leaves it (clicks, arrows, another file, a dialog) and on Esc (after the
  completion list, if that's open). Moving or typing inside the call asks the server
  again, so the active parameter follows the caret. Show Parameter Hints (Tools menu,
  "LSP: Show Parameter Hints" in the palette, Ctrl+Shift+Space like VS Code) asks for it
  at the caret on demand ("No signature help here" when there's none); shown outside
  parentheses, it closes as soon as the caret moves. A server's retrigger characters ask again only while the popup is open.
- **Format Document** (LSP › Format Document, also in the right-click menu) applies the
  server's formatting as one undo step.
- **Format on save** (`format_on_save`, default off): Cmd+S first asks
  the server to format the file, then saves it once the edits arrive (or as it is if
  formatting fails). Saving again while it waits saves right away, so a server that
  never answers can't block saving. Files without a server that can format are saved
  directly.
- **Schemas for FarSub's own TOML files** (decided 2026-11-18): there's no TOML-native
  schema standard; TOML tools use JSON Schema. FarSub generates one per kind of file from
  the structs that read them (so they can't drift; doc comments become the
  explanations) and writes them to `<data>/schemas/` whenever taplo starts. taplo gets
  them through its `evenBetterToml.schema.associations` setting: your settings file and
  `Default Settings.toml`, keymap.toml and `Default Key Bindings.toml`, every
  `.farsub-project`, and the `languages/` and `servers/` files of your config folder.
  That gives errors for misspelled or mistyped settings and unknown command ids, key
  completion, and hover explanations. Your own associations in taplo's settings win.
  Taplo only checks `*.toml` files unless its config file includes others (a
  `.farsub-project` would just get "this document has been excluded"), so for a root
  with no `.taplo.toml` / `taplo.toml` of its own FarSub writes `<data>/schemas/taplo.toml`
  (`include = ["**/*.toml", "**/*.farsub-project"]`) and sets
  `evenBetterToml.taplo.configFile.path` to it. A root's own Taplo config, or a
  `configFile.path` in your taplo server settings, wins. An unsaved buffer (New
  Project's, before its first save) has no language server; checks start once it's
  saved.
  taplo learns its settings after the file is already open and doesn't re-check it, so
  when it reports a new association (`taplo/didChangeSchemaAssociation`) FarSub sends
  the document again.
