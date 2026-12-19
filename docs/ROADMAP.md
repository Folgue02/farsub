# FarSub 1.0 roadmap

1.0 is a promise more than a feature count: the files you write for FarSub keep working
across updates, it never loses work, and someone else can install it and use it every day
on macOS, Windows and Linux. Until then, 0.x versions keep coming out as pre-releases.

Steps are in order; each one also exercises FarSub for real, so it doubles as a
reliability test of what's already there. Decisions move into [the spec](SPEC.md) as they
are made; this page only says what's left and why.

## 1. Finish the Spring Boot work

The goal set on 2026-12-19: FarSub is enough to develop a Spring Boot API. Every piece is a
general mechanism, described in data files, that fits at least two other languages and
ships with their definitions and tests from the start.

- [x] Lombok in jdtls (`-javaagent`, installer `[[install.files]]` and recipe revisions)
- [x] Tasks: task files per kind of project, Run Task / Run Last Task, task terminals,
      Cmd+click on `file:line` in terminal output
- [x] Try the Java checklist on a real project: Go to Definition into library jars, hover
      and definition on Lombok members, completion with auto-import, code actions,
      rename across files, find references, format, edits in one file seen in another
      (`java_checklist_with_jdtls` in src/tests.rs runs it with jdtls on a copy of
      notes-api; it found and fixed library-jar definitions and completion order)
- [x] `.http` request files: write requests next to the code, run them (Alt+Enter or
      right-click), see the response beside them
- [x] Moving and renaming files updates the code (language servers' file operations), and
      edits that rename files (Rename Symbol on a Java class) rename them
- [ ] Test under the caret: run the test method or class the caret is in (Java, Rust,
      Python, JavaScript at least)
- [ ] Relaying between language servers, for the Spring Boot language server
      (`application.properties` / `.yml` completion, bean navigation), which needs jdtls

Not planned for 1.0: a debugger (Debug Adapter Protocol). It's the biggest gap for API work
but also the biggest job; 1.0 ships without it and says so.

## 2. Packages that carry tools

Packages already bring themes, highlight queries, icons and grammars. They should also
bring task files, server files and schemas, so "Spring Boot support" can ship as one
package instead of being built in. This settles the extension format before 1.0, since
after 1.0 it can't change freely. No packages that run code.

## 3. Review the formats

Everything people write by hand becomes a compatibility promise at 1.0: settings, the
keymap and command ids, menus, language, server, grammar and task files, project and
workspace files, package layout.

- [ ] Read every key and command id once more: names that are clear, consistent and
      worth keeping
- [ ] Every rename keeps the old name working (as the keymap already does for
      `sidebar_new_file`), and the config error line says what to use instead
- [ ] Every format has a schema and a test that the built-in files pass it

## Checked so far

- 2026-12-19, big files and long sessions (stress tests in `src/tests/stress.rs`): big
  logs, a 2 MB one-line file, big JSON and Java files, binary files, 300 tabs, 21
  terminals, a terminal printing 2 million lines. The one-line file was unusable (11 s
  Find, 0.3 s a keystroke, 1 GB more memory) and is fixed; the rest held up. Not covered
  yet: hours-long sessions with language servers attached, and waking from sleep.

## Later steps

Not yet planned in detail:
- Distribution: macOS signing and notarization (needs an Apple Developer ID), Windows
  signing, a notice when a new version is out
- A user guide for newcomers
- A few weeks of daily use as the final check

## Not for 1.0

Collaboration, remote editing over SSH, plugins that run code.
