# Log

Newest first. One entry per session; the commits hold the details.

## 2026-12-20: the sidebar lists dot files

Branch: `feature/show-dotfiles` (from `develop`), on the owner's Linux machine.

- Owner: show dot files in the sidebar by default; a project file may say otherwise.
- New setting `show_hidden_files` (default true), which a project's `[settings]` can set
  to false. The `.` key now flips that setting for the window (`App.hidden_flipped`,
  saved in the session as `hidden_flipped`). The old session field `show_hidden` is
  ignored, so old sessions don't keep hiding them.
- Goto Anything and Find in Files still skip dot files (unchanged).
- Tests: `sidebar_lists_dot_files_unless_the_project_hides_them`. `test_config` sets
  `show_hidden_files = false`: the test's own `.farsub-test-*` folders sit in the project.
- A `target/` shared with a deleted worktree left a build script pointing at the
  worktree (`build.rs` panicked reading `runtime/`); `touch build.rs` fixes that.

## 2026-12-20: method stubs from completion keep the indentation

Branch: `feature/completion-indent` (from `develop`), on the owner's Linux machine.

- The owner reported that a stub generated for an interface method landed at indent 0
  (jdtls). Asked jdtls directly: its override completion item sends
  `@Override\npublic double area() {\n\t…\n}` with `insertTextMode: 2` (adjust
  indentation), which leaves indenting the lines after the first to the editor; FarSub
  inserted them as they came. The "Add unimplemented methods" quick fix is a different
  path and comes already indented (with tabs).
- Fixed: `Buffer::indent_inserted` gives those lines the line's indentation and writes
  the item's tabs and spaces the way the file indents; `CompItem.adjust_indent` is false
  only for `insertTextMode` asIs. FarSub now declares `insertTextModeSupport`.
- Tests: `inserted_text_follows_the_line_indentation` (unit),
  `completion_stub_follows_the_line_indentation` (fake server). Checked with real jdtls
  through the headless GUI: `are` + Enter in a class body gives a stub indented by 4/8.
- Open: workspace edits (quick fixes) are applied as sent, so jdtls's tabs land in a
  file indented with spaces.

## 2026-12-20: completion keeps up with typing and Backspace; hover popup

Branch: `feature/completion-session` (from `develop`), on the owner's Linux machine.

- The owner (Spring Boot project) reported: the list kept filtering old results until
  Ctrl+Space, and after a typo (`sessionCreat` + a wrong letter) Backspace never brought
  `sessionCreation` back. The first was the build lacking `feature/jpa-completion`
  (checked with real jdtls: `develop` refreshes). The second was FarSub's: a list with no
  matches was dropped, and deleting never asked again; also the list only opened at the
  third letter.
- Fixed: a list with no matches stays hidden instead of being dropped; deleting back
  before where the list was asked for asks again; suggestions open from the first
  letter. Owner asked for the usual behavior of editors, not something new.
- Tests: `completion_survives_typos_and_backspace` (fake server). Verified with real
  jdtls on a small JDK-only project: `S` opens the list, `StringBuildex` hides it,
  Backspace shows `StringBuilder` at once.
- Found on the way: an answer for a word the cursor had already left (`2` then `)`)
  opened a list; such late answers are now dropped.
- Hover popup (owner: "can't be scrolled, no highlighting"): the server's Markdown is
  drawn with egui_commonmark (as the preview), code blocks highlighted with FarSub's own
  highlighter and theme (`HoverPart`, `App::hover_parts`); code items jdtls marks as Java
  become Java code blocks. The popup scrolls (60% of the editor at most) and takes the
  wheel from the editor. Test: `hover_highlights_code_and_scrolls` (fake server);
  checked with real jdtls on `computeIfAbsent`.
- `tasks_run_in_a_terminal_and_output_links_open_files` fails on this machine with and
  without these changes (not looked into). `lakescript_signature_help_through_the_gui`
  failed once in a full run and passed when rerun.
- Merged into `develop` and pushed.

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
