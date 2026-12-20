# Log

Newest first. One entry per session; the commits hold the details.

## 2026-12-20: completion of annotations (`@Id`)

Branch: `feature/jpa-completion` (from `develop`).

- The owner, starting real Spring Boot work, found `@Id` never offered
  `jakarta.persistence.Id`, even typed fully qualified. Cause (FarSub, not jdtls): jdtls
  sends at most 50 items and marks the list incomplete; FarSub kept filtering the first
  50 instead of asking again. Fixed: incomplete lists are asked for again on every edit,
  and only the newest answer is shown (late answers to older requests replaced the list).
- Tests: `incomplete_completion_lists_are_asked_for_again` (fake server) and the ignored
  `jdtls_annotation_completion` (real jdtls: `@Id`, `@jakarta.persistence.I`, `@Colu`,
  `@GeneratedV`). The Java checklist still passes.

## 2026-12-19: HTTP files, file moves, Java checklist, agent notes

Branches: `develop`, `feature/file-operations`, `feature/java-checklist`.

- Merged `feature/tasks`, `feature/big-files`, `feature/http-files` into `develop`.
- HTTP files: renamed Send Request → **Run Request**; it's in the editor's right-click
  menu (first item) and the palette, only in `.http` / `.rest` files.
- **File moves refactor code** (owner asked for IntelliJ-like behavior without anything
  Java-specific): LSP file operations. Found and fixed: workspace edits ignored file
  create/rename/delete steps. Found while testing with jdtls: it plans a move only into a
  package folder it knows, so missing destination folders are created and announced
  (`didChangeWatchedFiles`) a second before asking. Verified with a fake server test and
  real jdtls on a copy of notes-api (it compiled afterwards).
- **Java checklist** run by the agent with real jdtls (`java_checklist_with_jdtls`):
  Lombok members, hover, definitions, references, completion with auto-import, code
  actions, format, unsaved edits seen across files. Fixed: definitions into library jars
  (new `[contents]` in server files; jdtls `jdt://` → `java/classFileContents`), and
  completion order (prefix matches keep the server's `sortText` order; `java.util.UUID`
  now first for `UUI`).
- Created `agents/` (this folder) because the owner continues on another computer.
- Merged everything into `develop` and pushed it; work continues from `develop`.
- Discussed next: test under the caret (owner wants the agent to test it itself),
  Spring Boot server relaying (must be a general mechanism, not ad hoc).

## Before 2026-12-19

Summarized from git history and the spec (the sessions themselves aren't recorded):

- v0.5.0 (2026-11-24), v0.6.0 (2026-12-13), v0.7.0 (2026-12-14): the editor core,
  tree-sitter highlighting with installable grammars, language servers with a built-in
  installer, completion/hover/signature help/code actions, multiple cursors, find in
  files, terminals, projects and hot exit, packages (themes, queries, icons), Markdown
  preview, PDF tabs, git gutter, .editorconfig, smart indentation, WakaTime, timers,
  file icons, macOS native menu.
- 2026-12-14 → 12-19: Lombok support for jdtls, Tasks, sideways sidebar scrolling, light
  gitflow adopted, the 1.0 roadmap (`docs/ROADMAP.md`), big-file performance work.
- The goal set for this period: make FarSub good for developing a Spring Boot API,
  through general mechanisms described in data files.
