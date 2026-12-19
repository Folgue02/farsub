# Conventions

How the owner wants FarSub worked on. These were stated by the owner over many sessions;
each has its reason where one was given. Follow them over any tool default.

## Working with the owner

- **Correct the owner.** If a request rests on a wrong assumption, conflicts with an
  earlier decision, or has a better alternative, say so briefly before implementing, then
  take the sensible reading. ("Correct me on anything I say.")
- **Prefer simple things that work** over clever or complete ones. Ask "is this too ad
  hoc?" yourself: the owner often does.
- **Commit or push only when asked.** Finishing a feature doesn't mean committing it.
  "Push" means the branches involved, never tags unless asked.
- **Test things yourself** before handing them over: unit/GUI tests, and real tools
  (language servers, build tools, live servers) where they're installed. Say plainly what
  was verified and what wasn't.
- Report failures honestly, with the output. A flaky test is named as flaky, with the
  evidence (e.g. it also fails without the change).

## Product rules

- The product is written **FarSub** in the interface and docs. Anything typed or stored
  stays lowercase `farsub` (command, files, folders, `FARSUB_*` variables).
- **Nothing hard-coded, nothing ad hoc.** Languages, servers, keys, menus, tasks live as
  data in `runtime/` (overridable from the user's config folder); code only implements
  general mechanisms. Support for one language or framework (Java, Spring Boot) must come
  from data files or from general protocols (LSP), never from code special-casing it.
  Example: file moves refactor code through LSP `workspace/willRenameFiles`, and library
  sources open through a server file's `[contents]` table, for any server.
- **Never mention other editors** in new docs, code or UI text (existing VS Code mentions
  in the spec are historical; don't add more).
- **Don't suggest code folding** (rejected 2026-11-15) **or a git panel / staging UI**
  (rejected 2026-12-12; gutter-level git is fine).
- Releases are GitHub **pre-releases** while the version is 0.x.
- Not for 1.0: collaboration, remote editing over SSH, plugins that run code, a debugger.

## Documentation

- `docs/SPEC.md` + `docs/spec/*.md` is a living specification: every behavior decision
  updates the matching page **in the same change**. Correct old statements instead of
  appending contradictions. New area = new page + an index line in `docs/SPEC.md`.
  Decisions carry their date ("decided 2026-12-19").
- `docs/ROADMAP.md`: tick items when done, with a pointer to how it's verified.
- `README.md` is the user-facing overview; keep it in step for visible features.
- Agent handoff notes go in `agents/` only (see `agents/README.md`), never mixed into
  code or `docs/`.
- Writing style: plain, short sentences; say what something does, not how impressive it
  is.

## Git

Light gitflow (since 2026-12-19, documented in `docs/spec/releases.md`):

- `master`: released versions only.
- `develop`: finished work collects here.
- `feature/<name>`: from `develop`, merged back into `develop` (merge commits,
  `Merge branch 'feature/x' into develop`).
- `hotfix/<name>`: from `master`, merged into `master` and `develop`.
- No release branches. A release: merge `develop` into `master`, run
  `scripts/bump-version.sh <patch|minor|major>` on `master` (commits "Release vX.Y.Z" and
  tags), push `master` and the tag, then merge `master` back into `develop`.
- **No `Co-Authored-By` or any AI attribution** in commit messages or PR bodies, even if
  a tool suggests it. The owner had existing trailers stripped from history.
- Commit messages: a one-line summary of the user-visible effect ("Moving and renaming
  files updates the code, through the language servers"), then a short body if needed.
- Keep unrelated work in separate commits.

## Code

- Rust 2024, eframe/egui 0.37, custom-painted GUI. Build: `cargo build`. Install the
  local build for the owner: `cargo install --path .` ("reinstall").
- Don't run `cargo fmt` on the whole repo: many files aren't rustfmt-clean and a repo-wide
  format buries the real change. Format only new files, or new code by hand.
- New state lives on `App` (`src/app/mod.rs`) and is handled in a focused module under
  `src/app/`; drawing goes in `src/gui/`. Pure logic (parsing, matching) goes in a
  top-level module with unit tests.
- Doc comments explain what and why in plain words; module docs (`//!`) say what the
  module is for.
- Command ids come from enum variant names (`RunRequest` → `run_request`); renaming a
  command that has been released must keep the old id working (as `sidebar_new_file`
  still maps to New). Unreleased ones (only on `develop` or a feature branch) can just
  be renamed.

## Tests

- `cargo test` runs unit tests and end-to-end GUI tests (`src/tests.rs`: egui_kittest
  drives the real GUI headlessly: keys, typing, clicks, screenshots via `shot`).
- Every feature gets a test. Use the helpers in `src/tests.rs` (`project`, `harness`,
  `press`, `typ`, `wait`, `steps`, `right_click`).
- Tests that need real external tools are `#[ignore]` and configured by environment
  variables, e.g. `java_checklist_with_jdtls`, `jdtls_moves_and_renames_classes`
  (`FARSUB_JAVA_PROJECT`, `FARSUB_JDTLS`), `send_every_request` (`FARSUB_HTTP_FILE`),
  and the stress tests in `src/tests/stress.rs`. Unix-only tests that need `python3`
  skip themselves when it's missing.
- Language-server behavior is tested with small fake servers (see `file_ops_server` in
  `src/tests.rs`) so tests don't depend on one language.
- Known flaky: `goto_anything_sees_files_created_outside` (relies on macOS file events
  arriving within 10 s; fails under load or when the machine's file watching is slow,
  also without any changes).
