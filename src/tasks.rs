//! Tasks: the build, test and run commands of the kind of project a folder is (Maven,
//! Gradle, Cargo, npm, Python…). Each kind is described by a data file,
//! `runtime/tasks/<name>.toml` (or `tasks/<name>.toml` in the config folder, which
//! replaces the built-in one of the same name). A task runs in a terminal, and
//! `file:line` in any terminal's output opens that file (Cmd+click; Ctrl+click elsewhere).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Deserialize;

/// A kind of project and its tasks (`tasks/<name>.toml`).
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TaskSet {
    /// Defaults to the file's name.
    #[serde(default)]
    pub name: String,
    /// Shown before each task's name ("Maven: Test").
    pub title: String,
    /// File names: a folder holding any of them is this kind of project. The nearest
    /// such folder above the current file is where its tasks run.
    pub markers: Vec<String>,
    /// The program, as the first of these that exists: a path (`{root}/mvnw`, the
    /// project's own wrapper) or a program on PATH (`mvn`). When none is found, the last
    /// is run anyway and your shell looks for it.
    #[serde(default)]
    pub program: Vec<String>,
    /// `program` on Windows, when it differs (`{root}/mvnw.cmd`).
    #[serde(default)]
    pub program_windows: Vec<String>,
    /// Regexes for this tool's way of pointing at code in its output, with named groups
    /// `file`, `line` and optionally `col` (Maven: `File.java:[12,5]`). `path:line:col`
    /// is understood everywhere without one.
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub tasks: Vec<TaskDef>,
    /// Tasks listed in a JSON file of the project (package.json's "scripts").
    #[serde(default)]
    pub scripts: Option<ScriptsFrom>,
}

/// `[[tasks]]`: one command.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TaskDef {
    pub name: String,
    /// The program's arguments: `{root}` is the project folder, `{file}` the current
    /// file (a task using it is offered only when a file is open).
    #[serde(default)]
    pub args: Vec<String>,
    /// Offered only when the project's marker file contains this text
    /// (`spring-boot` in pom.xml for the Spring Boot run task).
    #[serde(default)]
    pub if_contains: Option<String>,
    /// Offered only when the current file has one of these extensions (`["py"]`).
    #[serde(default)]
    pub file_types: Vec<String>,
    /// Extra environment variables.
    #[serde(default)]
    pub env: HashMap<String, String>,
}

/// `[scripts]`: one task per key of a JSON object in a project file.
#[derive(Clone, Debug, Deserialize, Default, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ScriptsFrom {
    /// The file, in the project folder ("package.json").
    pub file: String,
    /// The object's key ("scripts").
    pub key: String,
    /// The program's arguments for each; `{name}` is the key (`["run", "{name}"]`).
    pub args: Vec<String>,
}

/// A task ready to run.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// "Maven: Test".
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
    /// The project folder (where the marker is).
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

impl Run {
    /// The command as you'd type it, relative to the project folder where it can be.
    pub fn command_line(&self) -> String {
        let short = |s: &str| -> String {
            let p = Path::new(s);
            let s = match p.strip_prefix(&self.cwd) {
                Ok(rel) if p.is_absolute() => format!("./{}", rel.display()),
                _ => s.to_string(),
            };
            if s.contains(' ') {
                format!("\"{s}\"")
            } else {
                s
            }
        };
        std::iter::once(short(&self.program))
            .chain(self.args.iter().map(|a| short(a)))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The tasks for `start` (the current file's folder): each kind of project whose marker
/// is in `start` or a folder above it, up to `top` (the window's folder), nearest first.
/// A kind found twice (a Maven module inside a Maven project) counts at the nearest.
pub fn detect(sets: &[TaskSet], start: &Path, top: &Path, file: Option<&Path>) -> Vec<Run> {
    let mut dirs: Vec<&Path> = start
        .ancestors()
        .take_while(|d| d.starts_with(top))
        .collect();
    if !dirs.contains(&top) {
        dirs.push(top);
    }
    let mut seen: Vec<&str> = vec![];
    let mut out = vec![];
    for dir in dirs {
        for set in sets {
            if seen.contains(&set.name.as_str()) {
                continue;
            }
            let found: Vec<PathBuf> = set
                .markers
                .iter()
                .map(|m| dir.join(m))
                .filter(|p| p.is_file())
                .collect();
            if found.is_empty() {
                continue;
            }
            seen.push(&set.name);
            out.extend(runs_of(set, dir, &found, file));
        }
    }
    out
}

fn runs_of(set: &TaskSet, root: &Path, markers: &[PathBuf], file: Option<&Path>) -> Vec<Run> {
    let marker_text: String = markers
        .iter()
        .filter_map(|m| std::fs::read_to_string(m).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let program = program_for(set, root);
    let root_s = root.display().to_string();
    let file_s = file.map(|f| f.display().to_string());
    let expand = |a: &str, name: &str| -> Option<String> {
        if a.contains("{file}") && file_s.is_none() {
            return None;
        }
        Some(
            a.replace("{root}", &root_s)
                .replace("{file}", file_s.as_deref().unwrap_or(""))
                .replace("{name}", name),
        )
    };
    let mut out = vec![];
    for t in &set.tasks {
        if t.if_contains
            .as_ref()
            .is_some_and(|s| !marker_text.contains(s.as_str()))
        {
            continue;
        }
        if !t.file_types.is_empty() {
            let ext = file
                .and_then(|f| f.extension())
                .map(|e| e.to_string_lossy().to_lowercase());
            if !ext.is_some_and(|e| t.file_types.iter().any(|x| x.eq_ignore_ascii_case(&e))) {
                continue;
            }
        }
        let Some(args) = t
            .args
            .iter()
            .map(|a| expand(a, ""))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut env: Vec<(String, String)> = t
            .env
            .iter()
            .map(|(k, v)| (k.clone(), expand(v, "").unwrap_or_default()))
            .collect();
        env.sort();
        out.push(Run {
            label: format!("{}: {}", set.title, t.name),
            program: program.clone(),
            args,
            cwd: root.to_path_buf(),
            env,
        });
    }
    if let Some(s) = &set.scripts {
        for name in json_keys(&root.join(&s.file), &s.key) {
            out.push(Run {
                label: format!("{}: {name}", set.title),
                program: program.clone(),
                args: s.args.iter().filter_map(|a| expand(a, &name)).collect(),
                cwd: root.to_path_buf(),
                env: vec![],
            });
        }
    }
    out
}

/// The keys of the object at `key` in a JSON file, in file order.
fn json_keys(path: &Path, key: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec![];
    };
    // serde_json's maps are sorted; take the order from the text instead.
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return vec![];
    };
    let Some(obj) = v.get(key).and_then(|o| o.as_object()) else {
        return vec![];
    };
    let mut keys: Vec<String> = obj.keys().cloned().collect();
    keys.sort_by_key(|k| text.find(&format!("\"{k}\"")).unwrap_or(usize::MAX));
    keys
}

/// The first of the set's programs that exists (see [`TaskSet::program`]).
pub fn program_for(set: &TaskSet, root: &Path) -> String {
    let list = if cfg!(windows) && !set.program_windows.is_empty() {
        &set.program_windows
    } else {
        &set.program
    };
    let root_s = root.display().to_string();
    let mut last = String::new();
    for p in list {
        let p = p.replace("{root}", &root_s);
        let is_path = p.contains('/') || p.contains('\\');
        if is_path {
            if is_runnable(Path::new(&p)) {
                return p;
            }
        } else {
            if crate::lsp::find_server(&p).is_some() {
                return p;
            }
            last = p;
        }
    }
    last
}

#[cfg(unix)]
fn is_runnable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_runnable(p: &Path) -> bool {
    p.is_file()
}

/// The command line that runs `run` the way your terminal would: through your shell,
/// so the PATH, JAVA_HOME… your shell sets up are there too (an app started from the
/// Dock gets a bare environment). Shells it doesn't know, and Windows, run the program
/// directly.
pub fn argv(run: &Run, shell: Option<&str>) -> Vec<String> {
    let direct = || {
        std::iter::once(run.program.clone())
            .chain(run.args.iter().cloned())
            .collect::<Vec<_>>()
    };
    if cfg!(windows) {
        return direct();
    }
    let shell = shell
        .map(String::from)
        .or_else(|| std::env::var("SHELL").ok())
        .filter(|s| !s.is_empty());
    let Some(shell) = shell else { return direct() };
    let name = Path::new(&shell)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // -i: zsh and bash read the file most people set PATH in (.zshrc / .bashrc) only
    // when interactive. "$@" passes the arguments through untouched, no quoting.
    let mut v = match name.as_str() {
        "zsh" | "bash" | "ksh" | "sh" | "dash" => {
            vec![
                shell.clone(),
                "-l".into(),
                "-i".into(),
                "-c".into(),
                "exec \"$@\"".into(),
                "farsub-task".into(),
            ]
        }
        "fish" => vec![
            shell.clone(),
            "-l".into(),
            "-i".into(),
            "-c".into(),
            "exec $argv".into(),
        ],
        _ => return direct(),
    };
    v.extend(direct());
    v
}

/// A place in terminal output that points at code: chars `start..end` of the line.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub file: String,
    pub line: Option<usize>,
    pub col: Option<usize>,
}

/// `path:line[:col]` (also `file://` URLs, `C:\…` paths and bare `Name.java:12` from
/// stack traces). Needs an extension, so `localhost:8080` isn't one.
const GENERIC: &str = r"(?:file://)?(?P<file>(?:[A-Za-z]:[\\/])?[\w.~/\\+@$-]*[\w+$-]\.[A-Za-z][\w]*):(?P<line>\d+)(?::(?P<col>\d+))?";

/// The link patterns: every task set's own, then the generic one. Bad regexes are
/// skipped (and reported by [`check`]).
pub fn patterns(sets: &[TaskSet]) -> Vec<Regex> {
    sets.iter()
        .flat_map(|s| s.links.iter())
        .filter_map(|p| Regex::new(p).ok())
        .chain(Regex::new(GENERIC).ok())
        .collect()
}

/// Problems in a task file, for the config error line.
pub fn check(set: &TaskSet) -> Result<(), String> {
    for p in &set.links {
        let r = Regex::new(p).map_err(|e| format!("links: {e}"))?;
        if !r.capture_names().any(|n| n == Some("file")) {
            return Err(format!("links: {p:?} has no (?P<file>…) group"));
        }
    }
    if set.markers.is_empty() {
        return Err("markers is empty".into());
    }
    Ok(())
}

/// The links in one line of output, earlier patterns first; overlapping matches of later
/// patterns are dropped.
pub fn find_links(text: &str, patterns: &[Regex]) -> Vec<Link> {
    let mut out: Vec<Link> = vec![];
    let char_at = |byte: usize| text[..byte].chars().count();
    for re in patterns {
        for c in re.captures_iter(text) {
            let (Some(m), Some(f)) = (c.get(0), c.name("file")) else {
                continue;
            };
            let (start, end) = (char_at(m.start()), char_at(m.end()));
            if out.iter().any(|l| start < l.end && l.start < end) {
                continue;
            }
            let num = |n: &str| c.name(n).and_then(|x| x.as_str().parse().ok());
            out.push(Link {
                start,
                end,
                file: f.as_str().to_string(),
                line: num("line"),
                col: num("col"),
            });
        }
    }
    out.sort_by_key(|l| l.start);
    out
}

/// The file a link names: absolute; else relative to the terminal's folder or one of
/// the window's folders; else (a bare name, as in Java stack traces) the first file of
/// that name in those folders.
pub fn resolve(file: &str, cwd: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let file = file.strip_prefix("file://").unwrap_or(file);
    let p = Path::new(file);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    let bases: Vec<&Path> = std::iter::once(cwd)
        .chain(roots.iter().map(PathBuf::as_path))
        .collect();
    if let Some(f) = bases.iter().map(|b| b.join(p)).find(|f| f.is_file()) {
        return Some(f);
    }
    if file.contains('/') || file.contains('\\') {
        return None;
    }
    for b in bases {
        let hit = ignore::WalkBuilder::new(b)
            .max_depth(Some(16))
            .build()
            .flatten()
            .find(|e| e.file_name() == file && e.file_type().is_some_and(|t| t.is_file()));
        if let Some(e) = hit {
            return Some(e.into_path());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin() -> Vec<TaskSet> {
        crate::config::Config::builtin().tasks
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("farsub-tasks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[cfg(unix)]
    fn make_runnable(p: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    fn make_runnable(_: &Path) {}

    fn labels(runs: &[Run]) -> Vec<&str> {
        runs.iter().map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn builtin_task_files_are_valid() {
        let sets = builtin();
        for name in ["maven", "gradle", "cargo", "npm", "python", "go"] {
            assert!(sets.iter().any(|s| s.name == name), "{name} missing");
        }
        for s in &sets {
            check(s).unwrap_or_else(|e| panic!("{}: {e}", s.name));
            assert!(!s.program.is_empty(), "{} has no program", s.name);
        }
    }

    #[test]
    fn maven_uses_the_projects_wrapper_and_offers_spring_boot_run_only_for_spring() {
        let d = tmp("maven");
        write(
            &d.join("pom.xml"),
            "<project><artifactId>x</artifactId></project>",
        );
        let file = d.join("src/main/java/A.java");
        write(&file, "class A {}");
        let runs = detect(&builtin(), file.parent().unwrap(), &d, Some(&file));
        assert!(labels(&runs).contains(&"Maven: Test"), "{runs:?}");
        assert!(!labels(&runs).iter().any(|l| l.contains("Spring")));
        // The wrapper, once there (and runnable), is used.
        let w = d.join(if cfg!(windows) { "mvnw.cmd" } else { "mvnw" });
        write(&w, "#!/bin/sh\n");
        make_runnable(&w);
        write(
            &d.join("pom.xml"),
            "<parent><artifactId>spring-boot-starter-parent</artifactId></parent>",
        );
        let runs = detect(&builtin(), &d, &d, None);
        let run = runs
            .iter()
            .find(|r| r.label == "Maven: Run Spring Boot App")
            .unwrap();
        assert_eq!(Path::new(&run.program), w);
        assert_eq!(run.args, ["spring-boot:run"]);
        assert_eq!(run.cwd, d);
        assert!(
            run.command_line().starts_with("./mvnw"),
            "{}",
            run.command_line()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gradle_kotlin_dsl_and_boot_run() {
        let d = tmp("gradle");
        write(
            &d.join("build.gradle.kts"),
            "plugins { id(\"org.springframework.boot\") version \"4.2.1\" }",
        );
        let runs = detect(&builtin(), &d, &d, None);
        assert!(labels(&runs).contains(&"Gradle: Build"), "{runs:?}");
        let boot = runs
            .iter()
            .find(|r| r.label == "Gradle: Run Spring Boot App")
            .unwrap();
        assert_eq!(boot.args, ["bootRun"]);
        // Without the wrapper, `gradle` itself.
        assert_eq!(boot.program, "gradle");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn npm_scripts_come_from_package_json_in_file_order() {
        let d = tmp("npm");
        write(
            &d.join("package.json"),
            r#"{"name": "x", "scripts": {"dev": "vite", "build": "vite build", "test": "vitest"}}"#,
        );
        let runs = detect(&builtin(), &d, &d, None);
        let npm: Vec<&Run> = runs
            .iter()
            .filter(|r| r.label.starts_with("npm:"))
            .collect();
        assert_eq!(
            npm.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
            ["npm: install", "npm: dev", "npm: build", "npm: test"]
        );
        assert_eq!(npm[2].args, ["run", "build"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn python_run_file_needs_a_python_file_and_prefers_the_projects_venv() {
        let d = tmp("python");
        write(&d.join("pyproject.toml"), "[project]\nname = \"x\"\n");
        let py = d.join("app/main.py");
        write(&py, "print(1)\n");
        let runs = detect(&builtin(), py.parent().unwrap(), &d, Some(&py));
        let run = runs
            .iter()
            .find(|r| r.label == "Python: Run Current File")
            .unwrap();
        assert_eq!(run.args, [py.display().to_string()]);
        assert!(labels(&runs).contains(&"Python: Test"));
        // Not offered for other files, nor without one.
        let md = d.join("README.md");
        write(&md, "");
        assert!(
            !labels(&detect(&builtin(), &d, &d, Some(&md))).contains(&"Python: Run Current File")
        );
        assert!(!labels(&detect(&builtin(), &d, &d, None)).contains(&"Python: Run Current File"));
        // A .venv in the project is used.
        let venv = d.join(if cfg!(windows) {
            ".venv/Scripts/python.exe"
        } else {
            ".venv/bin/python"
        });
        write(&venv, "");
        make_runnable(&venv);
        let runs = detect(&builtin(), &d, &d, Some(&py));
        assert_eq!(Path::new(&runs[0].program), venv);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nearest_project_wins_and_each_kind_counts_once() {
        // A Cargo workspace with a member crate; an npm frontend beside it.
        let d = tmp("nested");
        write(&d.join("Cargo.toml"), "[workspace]\nmembers = [\"core\"]\n");
        write(&d.join("core/Cargo.toml"), "[package]\nname = \"core\"\n");
        let f = d.join("core/src/lib.rs");
        write(&f, "");
        write(
            &d.join("web/package.json"),
            r#"{"scripts": {"dev": "vite"}}"#,
        );
        let runs = detect(&builtin(), f.parent().unwrap(), &d, Some(&f));
        let cargo: Vec<&Run> = runs
            .iter()
            .filter(|r| r.label.starts_with("Cargo:"))
            .collect();
        assert!(!cargo.is_empty());
        assert!(cargo.iter().all(|r| r.cwd == d.join("core")), "{cargo:?}");
        // web/ isn't above the file: no npm tasks.
        assert!(!runs.iter().any(|r| r.label.starts_with("npm")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_with_no_project_has_no_tasks() {
        let d = tmp("none");
        write(&d.join("notes.txt"), "");
        assert!(detect(&builtin(), &d, &d, None).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Real output of each tool (paths shortened), and where it points.
    #[test]
    fn links_in_real_output() {
        let pats = patterns(&builtin());
        let one = |line: &str| -> (String, Option<usize>, Option<usize>) {
            let ls = find_links(line, &pats);
            assert_eq!(ls.len(), 1, "{line}: {ls:?}");
            (ls[0].file.clone(), ls[0].line, ls[0].col)
        };
        let s = |x: &str| x.to_string();
        // Maven (javac through the compiler plugin).
        assert_eq!(
            one(
                "[ERROR] /Users/a/notes-api/src/main/java/dev/farsub/notes/Note.java:[22,9] cannot find symbol"
            ),
            (
                s("/Users/a/notes-api/src/main/java/dev/farsub/notes/Note.java"),
                Some(22),
                Some(9)
            )
        );
        // Gradle: javac, and Kotlin.
        assert_eq!(
            one(
                "/Users/a/todo-api/src/main/java/dev/farsub/todo/Todo.java:12: error: ';' expected"
            ),
            (
                s("/Users/a/todo-api/src/main/java/dev/farsub/todo/Todo.java"),
                Some(12),
                None
            )
        );
        assert_eq!(
            one("e: file:///Users/a/app/src/main/kotlin/App.kt:7:13 Unresolved reference 'x'."),
            (s("/Users/a/app/src/main/kotlin/App.kt"), Some(7), Some(13))
        );
        // A Java stack trace names just the file.
        assert_eq!(
            one("\tat dev.farsub.notes.NoteController.get(NoteController.java:31) ~[classes/:na]"),
            (s("NoteController.java"), Some(31), None)
        );
        // Cargo.
        assert_eq!(
            one("  --> src/main.rs:3:5"),
            (s("src/main.rs"), Some(3), Some(5))
        );
        assert_eq!(
            one("thread 'main' panicked at src/lib.rs:10:9:"),
            (s("src/lib.rs"), Some(10), Some(9))
        );
        // Python tracebacks.
        assert_eq!(
            one("  File \"/Users/a/app/main.py\", line 4, in <module>"),
            (s("/Users/a/app/main.py"), Some(4), None)
        );
        // Node stack traces and TypeScript.
        assert_eq!(
            one("    at Object.<anonymous> (/Users/a/web/index.js:3:7)"),
            (s("/Users/a/web/index.js"), Some(3), Some(7))
        );
        assert_eq!(
            one("src/app.ts(14,3): error TS2322: Type 'string' is not assignable"),
            (s("src/app.ts"), Some(14), Some(3))
        );
        // Go.
        assert_eq!(
            one("./main.go:8:2: undefined: x"),
            (s("./main.go"), Some(8), Some(2))
        );
        // Windows paths.
        assert_eq!(
            one(r"C:\work\app\src\main.rs:3:5"),
            (s(r"C:\work\app\src\main.rs"), Some(3), Some(5))
        );
        // Not links: addresses, versions, times.
        for line in [
            "Tomcat started on port 8080 (http) with context path '/'",
            "Listening on http://localhost:8080/notes",
            "Started at 12:30:45.123 on 127.0.0.1:5432",
            "[INFO] BUILD SUCCESS",
        ] {
            assert!(
                find_links(line, &pats).is_empty(),
                "{line}: {:?}",
                find_links(line, &pats)
            );
        }
    }

    #[test]
    fn link_columns_are_chars_not_bytes() {
        let pats = patterns(&[]);
        let ls = find_links("→ é src/a.rs:1:2", &pats);
        assert_eq!((ls[0].start, ls[0].end), (4, 16));
    }

    #[test]
    fn resolving_link_files() {
        let d = tmp("resolve");
        let f = d.join("src/main/java/dev/x/NoteController.java");
        write(&f, "");
        // Relative to the terminal's folder, or to a window folder.
        assert_eq!(
            resolve("src/main/java/dev/x/NoteController.java", &d, &[]),
            Some(f.clone())
        );
        assert_eq!(
            resolve(
                "main/java/dev/x/NoteController.java",
                Path::new("/nonexistent"),
                &[d.join("src")]
            ),
            Some(f.clone())
        );
        // Absolute, and as a file:// URL.
        assert_eq!(
            resolve(&f.display().to_string(), Path::new("/"), &[]),
            Some(f.clone())
        );
        // A bare name is searched for.
        assert_eq!(resolve("NoteController.java", &d, &[]), Some(f.clone()));
        // Missing files aren't links.
        assert_eq!(resolve("Nope.java", &d, &[]), None);
        assert_eq!(resolve("src/Nope.java", &d, &[]), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn tasks_run_through_the_users_shell() {
        let run = Run {
            label: "x".into(),
            program: "./mvnw".into(),
            args: vec!["test".into(), "-Dtest=A B".into()],
            cwd: PathBuf::from("/p"),
            env: vec![],
        };
        assert_eq!(
            argv(&run, Some("/bin/zsh")),
            [
                "/bin/zsh",
                "-l",
                "-i",
                "-c",
                "exec \"$@\"",
                "farsub-task",
                "./mvnw",
                "test",
                "-Dtest=A B"
            ]
        );
        assert_eq!(argv(&run, Some("/opt/homebrew/bin/fish"))[4], "exec $argv");
        // A shell it doesn't know: the program directly.
        assert_eq!(
            argv(&run, Some("/usr/bin/nu")),
            ["./mvnw", "test", "-Dtest=A B"]
        );
    }
}
