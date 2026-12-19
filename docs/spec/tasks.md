# Tasks

Build, test and run commands for the kind of project the current file is in. Decided
2026-12-19, as the first general piece of support for working on a Spring Boot API: no
mechanism is built for one language. Each kind of project is a data file, and the built-in
ones cover Maven, Gradle, Cargo, npm, Python and Go from the start.

## Task files

- `runtime/tasks/<name>.toml` are built in. A `tasks/<name>.toml` in the config folder
  replaces the built-in file of the same name, or adds a new kind. Packages will be able to
  bring task files too (later).
- Each file has:
  - `title`, shown before every task name ("Maven: Test").
  - `markers`: file names that make a folder this kind of project (`pom.xml`;
    `build.gradle`, `build.gradle.kts`, `settings.gradle…`; `Cargo.toml`; `package.json`;
    `pyproject.toml`, `setup.py`, `requirements.txt`…; `go.mod`).
  - `program`: candidates tried in order. A path such as `{root}/mvnw` counts when it
    exists and can be run, and a name counts when it's on PATH. So the project's own
    wrapper (`mvnw`, `gradlew`) or virtualenv (`.venv/bin/python`) wins over the global
    tool. When none is found, the last name is run anyway and the shell looks it up.
    `program_windows` replaces the list on Windows (`mvnw.cmd`, `gradlew.bat`).
  - `[[tasks]]`, each with:
    - `name` and `args`. In `args`, `{root}` is the project folder and `{file}` the current
      file; a task that uses `{file}` is offered only while a file is open.
    - `if_contains`: offered only when the marker file contains the text. "Run Spring Boot
      App" (`spring-boot:run`, `bootRun`) needs `spring-boot` /
      `org.springframework.boot`.
    - `file_types`: offered only for files with those extensions (Python's "Run Current
      File").
    - `env`: extra environment variables.
  - `[scripts]`: one task per key of a JSON object in a project file, in file order. npm
    uses it for package.json's `scripts`, which run with `npm run <name>`.
  - `links`: regexes for the tool's own way of pointing at code (see Output links).
- Task files are checked against a schema (`tasks.json`), like language and server files,
  and a bad regex or empty `markers` is a config error.

## Which tasks are offered

Folders are searched from the current file's folder up to the window folder it is in (or
the window's first folder when no file is open). Every kind of project found there is
offered, the nearest first, and each kind only at its nearest folder. A task runs in that
folder. So in a Cargo workspace, a member crate's file gets that crate's Cargo tasks, and
an npm frontend in a sibling folder isn't offered for a Java file.

## Running

- **Tasks: Run Task…** (Cmd+Shift+B, Tools menu): a palette of the offered tasks, each
  with its command line (`./mvnw test`). The last task run starts selected, so
  Cmd+Shift+B, Enter repeats it.
- **Tasks: Run Last Task** (Cmd+Alt+B) runs the last task again, in the folder and with the
  arguments it had, from any file. With no task run yet, it opens the palette.
- A task runs in a terminal in the bottom panel, titled "Maven: Test · notes-api". It goes
  through your shell (`$SHELL -l -i -c`, or `terminal_shell`), so PATH, JAVA_HOME and the
  rest are what your terminal has, even when FarSub was started from the Dock. Shells
  other than sh, bash, zsh, ksh, dash and fish, and Windows, run the program directly.
- A task's terminal stays open after the program exits, whatever the exit code, so a
  passing test run's output can be read. A key press then closes it, like any finished
  terminal.
- Running a task again closes its previous terminal first, stopping it if it's still
  running (a Spring Boot app restarts this way). Other tasks' terminals stay.

## Output links

In every terminal, not only task terminals, holding Cmd (Ctrl elsewhere) over a place in
the output that points at code underlines it, and clicking opens the file at that line
and column. Jump Back returns.
- Understood everywhere: `path:line` and `path:line:col`, including `file://` URLs,
  Windows paths and bare names from stack traces (`(NoteController.java:31)`). The file
  name needs an extension, so `localhost:8080` and times aren't links.
- From task files: Maven's `File.java:[12,5]`, Python's `File "x.py", line 4` and
  TypeScript's `file.ts(14,3)`.
- Relative paths are tried from the terminal's folder, then each window folder. A bare
  name is searched for in those folders (ignored files skipped), and the first file with
  that name wins. Only places whose file exists are underlined.
- Lines the terminal wrapped are joined, so a long path split over two rows is still one
  link.
