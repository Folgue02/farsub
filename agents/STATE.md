# State

Last updated: 2026-12-19, end of a session on the owner's Mac.

## Branches

Latest release: **v0.7.0** (2026-12-14) on `master`.

| Branch | Where it stands |
| --- | --- |
| `master` | v0.7.0. Pushed. |
| `develop` | Has `feature/tasks`, `feature/big-files`, `feature/http-files` merged. **Several commits not pushed** (origin/develop is at "Document the branches…"). |
| `feature/file-operations` | From `develop`. Run Request rename + file moves through language servers. Not merged, not pushed. |
| `feature/java-checklist` | From `feature/file-operations` (so it contains it). Java checklist fixes + these agent notes. Not merged, not pushed. **The newest work is here.** |
| `feature/big-files`, `feature/http-files`, `feature/tasks` | Already merged into `develop`; can be deleted. |

To continue on another computer, the owner has to push first (agents only push when
asked). The simplest path: merge `feature/java-checklist` into `develop` (it includes
`feature/file-operations`), then push `develop`.

## What's done since v0.7.0 (unreleased)

- Tasks: per-project build/test/run commands from data files (`runtime/tasks/`).
- Big files and long lines stay fast (stress tests in `src/tests/stress.rs`).
- `.http` request files: Run Request (Alt+Enter, right-click, palette) with the response
  in a tab beside the file.
- Sidebar rename/move asks language servers for the code changes the move needs
  (`willRenameFiles`), asks the owner, applies them; workspace edits now create, rename
  and delete files (Rename Symbol on a Java class renames its file).
- Java checklist verified with real jdtls (`java_checklist_with_jdtls`, all 11 checks
  pass): fixed Go to Definition into library jars (server files' `[contents]`), and
  completion now keeps the server's order for prefix matches.

## Next steps (roadmap section 1, in this order)

1. **Test under the caret**: run the test method/class the caret is in, for Java, Rust,
   Python and JavaScript at least, described in data (likely next to the task files in
   `runtime/tasks/`). The owner wants it tested end to end by the agent, in small sample
   projects per language. Open question: pytest isn't installed on the owner's Mac; ask
   before installing it (a virtual environment in the playground was proposed).
2. **Spring Boot language server relaying**: the Spring Boot server sends custom requests
   (`sts/...`) that must be forwarded to jdtls as commands, and jdtls must load the Spring
   tools' extension jars. The owner insists it be done **without ad hoc code**: a general
   "forward these requests from server A to server B" mechanism described in server files.
   First step: read the official Spring Boot extension's source to list the real messages,
   including the classpath-listener callbacks (jdtls → client → Spring server), and tell
   the owner if any can't be expressed as data.
3. Then roadmap sections 2 (packages that carry tools) and 3 (review the formats); see
   `docs/ROADMAP.md`.

## Things to know

- **Sample projects aren't in this repo.** They live next to it on the owner's Mac, in
  `../playground/` (relative to the repo): `playground/spring/notes-api` (Spring Boot +
  Lombok + JPA, with `notes.http`) and `playground/http/sample.http` (a tour against
  httpbin.org). On another computer, copy them over or make new ones; the Java checklist
  test expects a project with `src/main/java/dev/farsub/notes/{Note,NoteController,NoteRepository}.java`.
- Running the Java checklist (copy the project first; the test edits and moves files):
  ```
  rsync -a --exclude target ../playground/spring/notes-api/ /tmp/notes-api/
  FARSUB_JAVA_PROJECT=/tmp/notes-api FARSUB_JDTLS=<data>/servers/jdtls/launch-jdtls \
    cargo test java_checklist -- --ignored --nocapture
  ```
  `<data>` is FarSub's data folder (`~/.local/share/farsub` on macOS/Linux). Install
  jdtls from FarSub (Tools › Language Servers) first; `launch-jdtls` includes Lombok.
- The owner tries the Java features by hand too ("daily use" is the last roadmap step);
  hours-long sessions with servers attached and waking from sleep aren't stress-tested.
- `goto_anything_sees_files_created_outside` is flaky on the owner's Mac (see
  CONVENTIONS.md › Tests).
