# Architecture

A map for finding your way; each module's `//!` comment says more. Product behavior is
in `docs/spec/`.

## Layers

- **`src/app/`**: all application state (`App`, in `mod.rs`) and every command,
  independent of the GUI toolkit. `App::run(Command)` (`run.rs`) dispatches commands;
  input arrives through `input.rs`; background threads report back as `AppEvent`s.
- **`src/gui/`**: draws `App` with egui's painter (everything is custom-painted) and
  turns egui input into `App` input. `Gui::frame` is one frame; `App::tick` runs every
  frame for timeouts and polling.
- **Top-level modules** (`src/*.rs`): pure or self-contained pieces: the text buffer
  (`editor.rs`), highlighting (`highlight.rs`, tree-sitter; `fallback.rs`, syntect), the
  LSP client (`lsp.rs`), config (`config.rs`), keymap/menus/commands, file tree
  (`tree.rs`), terminal, search, tasks, http files, packages, installer, etc.
- **`runtime/`**: the built-in data, embedded at build time and overridable from the
  user's config folder: `languages/`, `servers/`, `tasks/`, `keymap.toml`, `menus.toml`,
  `themes/`, `queries/`, `syntaxes/`, `icons/`, `scopes.toml`, `fonts/`.

## Key mechanisms

- **Commands**: `src/commands.rs` lists every command `(Variant, "Title", in_palette)`;
  the id is the snake_case variant name. Keys bind ids in `runtime/keymap.toml` (with
  contexts like `"editor"`, `"sidebar"`), menus in `runtime/menus.toml` (including
  `[context.*]` right-click menus). `App::enabled` (`app/menus.rs`) decides when a
  command applies; `only_when_enabled` (`app/context_menu.rs`) hides context items that
  don't apply.
- **Buffers**: `Buffer` (`editor.rs`) holds lines, cursors, undo, highlighting cache, a
  `group` (editor column). Special tabs are buffers with a marker: `read_only`, `title`
  for pathless tabs, `response_of` (HTTP response), `source_uri` (a server-provided
  source such as a class in a jar), `preview` (Markdown), `pdf`, terminals.
- **Language servers**: `lsp.rs` has `Client` (one process per server and project root,
  JSON-RPC over stdio, reader/writer threads) and `Manager`. Requests carry a `Pending`
  tag; answers come back through `App::on_lsp` → `on_response` (`app/lsp_client.rs`).
  Server files (`runtime/servers/*.toml`, `ServerConfig` in `config.rs`) describe command,
  root markers, settings, initialization options, `[contents]` (non-file address schemes
  → request for their text) and `[install]` recipes (`installer.rs`, a small package
  manager into the data folder).
- **Workspace edits** (`apply_workspace_edit`, `app/lsp_client.rs`): applied step by
  step: text edits into buffers (opened as needed, left unsaved), file create / rename
  (tabs follow via `rebind_paths`) / delete (to the Trash).
- **File moves** (`app/file_moves.rs`): sidebar rename/move → `willRenameFiles` to
  servers whose `workspace.fileOperations` filters match → confirm → move →
  `didRenameFiles`.
- **Highlighting**: tree-sitter grammars (core compiled in, others installed at runtime by
  `grammar_install.rs`) with queries in `runtime/queries/`; syntect fallback for the rest;
  `scopes.toml` maps scopes to theme colors.
- **Sessions**: hot exit and workspaces (`workspace.rs`, `app/session.rs`); projects are
  `.farsub-project` TOML files (`project.rs`).
- **Schemas** (`schemas.rs`): JSON Schemas generated from the config structs (schemars)
  so taplo checks FarSub's own TOML files; doc comments on config fields become the
  explanations, so write them for users.

## Tests

- `src/tests.rs`: end-to-end GUI tests with egui_kittest (headless wgpu). `Gui::headless`
  builds the app on a temp project; helpers drive keys and clicks.
- `src/tests/stress.rs`: ignored stress tests (big files, many tabs, terminal floods).
- Unit tests sit next to the code they test (`#[cfg(test)] mod …`).
