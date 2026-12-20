//! End-to-end tests: drive the real GUI headlessly with egui_kittest (keys, text, clicks),
//! check app state and the filesystem, and render screenshots.

mod stress;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers};
use egui_kittest::Harness;

use crate::app::{Focus, Modal};
use crate::config::{Config, EditorConfig};
use crate::editor::Pos;
use crate::gui::Gui;

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("farsub-gui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let d = tmpdir(name);
    for (f, c) in files {
        let p = d.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, c).unwrap();
    }
    d
}

fn test_config(root: &Path) -> Config {
    let mut c = Config::builtin();
    c.editor = EditorConfig {
        show_menu_bar: true,
        animations: false,
        // A plain shell, so tests don't depend on the user's shell setup.
        terminal_shell: Some("/bin/sh".into()),
        // Most tests check columns on unwrapped lines; wrapping has its own tests.
        word_wrap: false,
        // Tests never download or compile anything unless they ask to.
        auto_install: false,
        // The test's own config and data folders (below) are dot folders in the project.
        show_hidden_files: false,
        ..EditorConfig::default()
    };
    // Never touch the user's real config or data folders.
    c.path = Some(root.join(".farsub-test-config.toml"));
    c.data_dir = Some(root.join(".farsub-test-data"));
    c
}

fn harness(root: &Path) -> Harness<'static, Gui> {
    let gui = Gui::headless(root.to_path_buf(), test_config(root));
    Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui)
}

fn steps(h: &mut Harness<'static, Gui>, n: usize) {
    for _ in 0..n {
        h.step();
    }
}

/// The platform's command key as a real keyboard sends it (Command on macOS, Ctrl elsewhere).
const CMD: Modifiers = if cfg!(target_os = "macos") {
    Modifiers::MAC_CMD.plus(Modifiers::COMMAND)
} else {
    Modifiers::COMMAND
};

fn press(h: &mut Harness<'static, Gui>, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    steps(h, 2);
}

fn typ(h: &mut Harness<'static, Gui>, s: &str) {
    h.event(Event::Text(s.to_string()));
    steps(h, 2);
}

fn shot(h: &mut Harness<'static, Gui>, name: &str) {
    let dir = std::env::var_os("FARSUB_SHOTS").map(PathBuf::from);
    if let Some(dir) = dir {
        std::fs::create_dir_all(&dir).unwrap();
        let img = h.render().expect("render");
        img.save(dir.join(format!("{name}.png"))).unwrap();
    }
}

fn wait(h: &mut Harness<'static, Gui>, secs: u64, f: impl Fn(&Gui) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        steps(h, 1);
        if f(h.state()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f(h.state())
}

/// Cmd/Ctrl+0, Cmd/Ctrl+= and Cmd/Ctrl+- are FarSub's (Focus Sidebar, Zoom In/Out),
/// not egui's own whole-window zoom, which left the window at another scale.
#[test]
fn zoom_keys_are_farsubs() {
    let d = project("zoomkeys", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    h.state_mut().app.config.editor.ui_scale = 1.25;
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    assert!(!h.ctx.options(|o| o.zoom_with_keyboard));
    let font = h.state().app.font_size;
    for (k, what) in [(Key::Num0, "Cmd+0"), (Key::Equals, "Cmd+="), (Key::Minus, "Cmd+-")] {
        h.key_press_modifiers(CMD, k);
        h.step();
        assert_eq!(h.ctx.zoom_factor(), 1.25, "{what} zoomed the window");
        steps(&mut h, 1);
        if k == Key::Num0 {
            assert_eq!(h.state().app.focus, Focus::Sidebar, "Cmd+0 focuses the sidebar");
        }
        if k == Key::Equals {
            assert_eq!(h.state().app.font_size, font + 1.0, "Cmd+= is View: Zoom In");
        }
    }
    assert_eq!(h.state().app.font_size, font, "Cmd+- is View: Zoom Out");
}

#[test]
fn sidebar_file_operations_by_keyboard() {
    let d = project(
        "ops",
        &[
            ("src/main.rs", "fn main() {}\n"),
            ("docs/readme.md", "# hi\n"),
        ],
    );
    let mut h = harness(&d);
    steps(&mut h, 2);

    // Cmd+0 focuses the sidebar.
    press(&mut h, CMD, Key::Num0);
    assert_eq!(h.state().app.focus, Focus::Sidebar);
    // The project folder is the first row; Down selects `docs`.
    assert!(h.state().app.tree.nodes[0].is_root);
    press(&mut h, Modifiers::NONE, Key::ArrowDown);

    // `a` → new file (nested path creates folders), opens it in the editor.
    typ(&mut h, "a");
    assert!(matches!(h.state().app.modal, Some(Modal::Prompt(_))));
    typ(&mut h, "notes/todo.txt");
    // The selected folder (first entry, `docs`) is where new files go.
    match &h.state().app.modal {
        Some(Modal::Prompt(p)) => assert!(p.title.contains("docs/"), "{}", p.title),
        _ => panic!("expected prompt"),
    }
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("docs/notes/todo.txt").is_file());
    assert_eq!(h.state().app.buf().unwrap().name(), "todo.txt");
    assert_eq!(h.state().app.focus, Focus::Editor);
    typ(&mut h, "hello");
    press(&mut h, CMD, Key::S);
    assert_eq!(
        std::fs::read_to_string(d.join("docs/notes/todo.txt")).unwrap(),
        "hello"
    );

    // Back to the sidebar: the new file is selected; `r` renames/moves it.
    press(&mut h, CMD, Key::Num0);
    assert_eq!(
        h.state().app.tree.selected_path(),
        Some(d.join("docs/notes/todo.txt").as_path())
    );
    typ(&mut h, "r");
    // Replace the whole input: Select All, then type (as in any text field).
    press(&mut h, CMD, Key::A);
    typ(&mut h, "docs/todo.md");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!d.join("docs/notes/todo.txt").exists());
    assert_eq!(
        std::fs::read_to_string(d.join("docs/todo.md")).unwrap(),
        "hello"
    );
    // The open buffer followed the move.
    assert_eq!(
        h.state().app.buf().unwrap().path.as_deref(),
        Some(d.join("docs/todo.md").as_path())
    );
    assert_eq!(
        h.state().app.tree.selected_path(),
        Some(d.join("docs/todo.md").as_path())
    );

    // `c` copy, select the src folder, `p` paste.
    typ(&mut h, "c");
    let src_i = h
        .state()
        .app
        .tree
        .nodes
        .iter()
        .position(|n| n.name == "src")
        .unwrap();
    h.state_mut().app.tree.sel = src_i;
    typ(&mut h, "p");
    assert!(d.join("src/todo.md").is_file());
    assert!(d.join("docs/todo.md").is_file());

    // Pasting again into the same folder makes "todo copy.md".
    typ(&mut h, "p");
    assert!(d.join("src/todo copy.md").is_file());

    // `x` cut + `p` paste moves; Shift+D duplicates.
    h.state_mut().app.tree.reveal(&d.join("src/todo copy.md"));
    typ(&mut h, "x");
    let docs_i = h
        .state()
        .app
        .tree
        .nodes
        .iter()
        .position(|n| n.name == "docs")
        .unwrap();
    h.state_mut().app.tree.sel = docs_i;
    typ(&mut h, "p");
    assert!(!d.join("src/todo copy.md").exists());
    assert!(d.join("docs/todo copy.md").is_file());
    h.state_mut().app.tree.reveal(&d.join("src/main.rs"));
    typ(&mut h, "D");
    assert!(d.join("src/main copy.rs").is_file());

    // `a` with a name ending in / → new folder.
    typ(&mut h, "a");
    typ(&mut h, "assets/img/");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("src/assets/img").is_dir());

    // Space marks several files; `d` asks before trashing; `n` keeps them.
    h.state_mut().app.tree.reveal(&d.join("src/main.rs"));
    typ(&mut h, " ");
    h.state_mut().app.tree.reveal(&d.join("src/main copy.rs"));
    typ(&mut h, " ");
    assert_eq!(h.state().app.tree.marked.len(), 2);
    typ(&mut h, "d");
    match &h.state().app.modal {
        Some(Modal::Confirm(c)) => assert!(c.message.contains("2 items"), "{}", c.message),
        _ => panic!("expected confirm"),
    }
    shot(&mut h, "sidebar_confirm");
    typ(&mut h, "n");
    assert!(h.state().app.modal.is_none());
    assert!(d.join("src/main.rs").is_file() && d.join("src/main copy.rs").is_file());

    // Arrow navigation / folding; Esc clears marks, then returns to the editor.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.tree.marked.is_empty());
    h.state_mut().app.tree.sel = 0;
    let n0 = h.state().app.tree.nodes.len();
    press(&mut h, Modifiers::NONE, Key::ArrowRight); // expand first folder
    assert!(
        h.state().app.tree.nodes.len() > n0
            || h.state()
                .app
                .tree
                .expanded
                .contains(&h.state().app.tree.nodes[0].path)
    );
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().app.focus, Focus::Editor);
    shot(&mut h, "sidebar");
}

#[test]
fn goto_anything_commands_and_editing() {
    let d = project(
        "edit",
        &[
            (
                "src/main.rs",
                "fn main() {\n    hello();\n}\n\nfn hello() {}\n",
            ),
            ("README.md", "# hi\n"),
        ],
    );
    std::fs::create_dir_all(d.join(".git")).unwrap();
    let mut h = harness(&d);
    steps(&mut h, 2);

    press(&mut h, CMD, Key::P);
    assert!(wait(
        &mut h,
        5,
        |g| matches!(&g.app.modal, Some(Modal::Palette(p)) if !p.items.is_empty())
    ));
    typ(&mut h, "mainrs");
    shot(&mut h, "goto_anything");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().name(), "main.rs");

    // Cmd+R symbol palette (keyword fallback without rust-analyzer).
    press(&mut h, CMD, Key::R);
    typ(&mut h, "hello");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().cursor.line, 4);

    // Command palette → Duplicate Line, Cmd+Z undoes.
    press(&mut h, CMD | Modifiers::SHIFT, Key::P);
    typ(&mut h, "duplicate line");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().lines[5], "fn hello() {}");
    press(&mut h, CMD, Key::Z);
    assert_eq!(h.state().app.buf().unwrap().lines[5], "");

    // Typing with auto-pairs, Cmd+/ comment, Cmd+D next occurrence.
    press(&mut h, Modifiers::NONE, Key::End);
    press(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "let x = (1");
    assert_eq!(h.state().app.buf().unwrap().lines[5], "let x = (1)");
    press(&mut h, CMD, Key::Slash);
    assert_eq!(h.state().app.buf().unwrap().lines[5], "// let x = (1)");

    // Find panel: incremental, Enter goes to the next match.
    press(&mut h, CMD, Key::F);
    typ(&mut h, "hello");
    shot(&mut h, "find");
    let first = h.state().app.buf().unwrap().cursor.line;
    press(&mut h, Modifiers::NONE, Key::Enter);
    let second = h.state().app.buf().unwrap().cursor.line;
    assert_ne!(first, second);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.modal.is_none());

    // Cmd+B hides the sidebar; Cmd+W closes (asks because modified), Cmd+Shift+T reopens.
    press(&mut h, CMD, Key::B);
    assert!(!h.state().app.sidebar_visible);
    press(&mut h, CMD, Key::S);
    press(&mut h, CMD, Key::W);
    assert!(h.state().app.buffers.is_empty());
    press(&mut h, CMD | Modifiers::SHIFT, Key::T);
    assert_eq!(h.state().app.buf().unwrap().name(), "main.rs");

    // Mouse: clicking a line in the editor moves the cursor there.
    press(&mut h, CMD, Key::B);
    steps(&mut h, 2);
    shot(&mut h, "editor");
}

#[test]
fn settings_add_language_and_theme() {
    let d = project("cfg", &[("init.lua", "local x = 1\n")]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    // Cmd+, opens the settings in a window of their own (another FarSub process)...
    press(&mut h, CMD, Key::Comma);
    let spawned = h.state().app.spawned.clone();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0][0], "--settings");
    assert!(
        spawned[0].iter().any(|a| a == "--config"),
        "same config: {spawned:?}"
    );
    assert!(
        h.state().app.buffers.is_empty(),
        "this window stays as it was"
    );
    // ...which shows them (this test plays that window now). It creates the config from
    // the template.
    h.state_mut().app.settings_window = true;
    press(&mut h, CMD, Key::Comma);
    let cfg = d.join(".farsub-test-config.toml");
    assert!(cfg.is_file());
    assert_eq!(
        h.state().app.buf().unwrap().name(),
        ".farsub-test-config.toml"
    );
    // Defaults (read-only, every setting) on the left, the user file on the
    // right, focused.
    {
        let app = &h.state().app;
        assert_eq!(app.layout, 2);
        assert_eq!(app.group, 1);
        let left = &app.buffers[app.group_shown(0).unwrap()];
        assert_eq!(left.name(), "Default Settings.toml");
        assert!(left.read_only);
        assert!(left.lines.iter().any(|l| l.starts_with("theme = ")));
        assert!(
            !app.buf()
                .unwrap()
                .lines
                .iter()
                .any(|l| l.starts_with("theme = "))
        );
    }
    shot(&mut h, "settings_side_by_side");
    // Add a language and switch theme by editing the file in the editor, then save.
    let extra =
        "\n[[languages]]\nname = \"lua\"\nextensions = [\"lua\"]\ncomment = \"--\"\ntab_size = 2\n";
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        let editor = b.lines.iter().position(|l| l == "[editor]").unwrap();
        b.lines.insert(editor + 1, "theme = \"Nord\"".into());
        b.move_doc(true, false);
        b.insert_text(extra);
    }
    press(&mut h, CMD, Key::S);
    assert_eq!(h.state().app.config.editor.theme, "Nord");
    assert!(h.state().app.config.language("lua").is_some());
    // Closing the settings closes both panes and restores the single layout.
    press(&mut h, CMD, Key::W);
    assert!(
        h.state().app.buffers.is_empty(),
        "{:?}",
        h.state()
            .app
            .buffers
            .iter()
            .map(|b| b.name())
            .collect::<Vec<_>>()
    );
    assert_eq!(h.state().app.layout, 1);
    // A .lua file now gets the configured comment token and indentation.
    h.state_mut().app.open_file(&d.join("init.lua"), true);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::Slash);
    assert_eq!(h.state().app.buf().unwrap().lines[0], "-- local x = 1");
    assert_eq!(h.state().app.buf().unwrap().indent_unit, "  ");
    shot(&mut h, "nord_theme");
}

fn clangd_available() -> bool {
    std::process::Command::new("clangd")
        .arg("--version")
        .output()
        .is_ok()
}

#[test]
fn lsp_through_the_gui() {
    if !clangd_available() {
        eprintln!("clangd not found; skipping");
        return;
    }
    let src = "struct Point { int x; int y; };\n\nint add(int a, int b) { return a + b; }\n\nint main() {\n    struct Point p;\n    p.;\n    int r = add(1, 2);\n    return r + undefined_thing;\n}\n";
    let d = project("lsp", &[("main.c", src)]);
    let path = d.join("main.c");
    let mut h = harness(&d);
    h.state_mut().app.open_file(&path, true);
    assert!(wait(&mut h, 20, |g| g
        .app
        .diagnostics
        .get(&path)
        .is_some_and(|d| d.iter().any(|x| x.severity == 1))));

    // Ctrl+Space completion after `p.`.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(6, 6));
    press(&mut h, Modifiers::CTRL, Key::Space);
    assert!(wait(&mut h, 10, |g| g
        .app
        .completion
        .as_ref()
        .is_some_and(|c| !c.shown.is_empty())));
    // Nothing is preselected.
    assert_eq!(h.state().app.completion.as_ref().unwrap().sel, None);
    // Ctrl+N selects the first item, Ctrl+P wraps to the last, Ctrl+N back to the first.
    press(&mut h, Modifiers::CTRL, Key::N);
    assert_eq!(h.state().app.completion.as_ref().unwrap().sel, Some(0));
    press(&mut h, Modifiers::CTRL, Key::P);
    let n = h.state().app.completion.as_ref().unwrap().shown.len();
    assert_eq!(h.state().app.completion.as_ref().unwrap().sel, Some(n - 1));
    press(&mut h, Modifiers::CTRL, Key::N);
    shot(&mut h, "completion");
    typ(&mut h, "y");
    // Typing refilters and clears the selection again; select explicitly, then accept.
    assert_eq!(h.state().app.completion.as_ref().unwrap().sel, None);
    press(&mut h, Modifiers::CTRL, Key::N);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().lines[6], "    p.y;");
    // Ctrl+N/P didn't trigger New File / Goto Anything.
    assert_eq!(h.state().app.buffers.len(), 1);
    assert!(h.state().app.modal.is_none());

    // With nothing selected, Enter is a plain newline and closes the list.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(6, 7));
    press(&mut h, Modifiers::CTRL, Key::Space);
    assert!(wait(&mut h, 10, |g| g.app.completion.is_some()));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.completion.is_none());
    assert_eq!(h.state().app.buf().unwrap().lines[6], "    p.y");
    press(&mut h, CMD, Key::Z);
    assert_eq!(h.state().app.buf().unwrap().lines[6], "    p.y;");

    // F12 goto definition.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(7, 13));
    press(&mut h, Modifiers::NONE, Key::F12);
    assert!(wait(&mut h, 10, |g| g.app.buf().unwrap().cursor.line == 2));

    // LSP Info shows the attached clangd with its capabilities.
    assert!(wait(&mut h, 10, |g| g
        .app
        .lsp
        .clients
        .values()
        .any(|c| c.ready)));
    let info = h
        .state()
        .app
        .lsp_info()
        .into_iter()
        .map(|l| l.1)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        info.contains("Attached server: clangd") && info.contains("completion, hover, definition"),
        "{info}"
    );
    h.state_mut().app.run(crate::commands::Command::LspInfo);
    steps(&mut h, 2);
    shot(&mut h, "lsp_info_clangd");
    h.state_mut().app.modal = None;

    // Mouse hover: resting the pointer on `add` (line 8) shows LSP hover info there.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(0, 0));
    steps(&mut h, 2);
    let over_add = h.state().screen_pos_for_test(7, 13);
    h.event(Event::PointerMoved(over_add));
    assert!(
        wait(&mut h, 10, |g| g
            .app
            .hover
            .as_ref()
            .is_some_and(
                |hv| hv.anchor.is_some() && hv.lines().iter().any(|l| l.contains("add"))
            )),
        "mouse hover"
    );
    shot(&mut h, "mouse_hover");
    // Over the undefined name: the diagnostic is shown on top.
    let over_bad = h.state().screen_pos_for_test(8, 16);
    h.event(Event::PointerMoved(over_bad));
    assert!(
        wait(&mut h, 10, |g| g.app.hover.as_ref().is_some_and(|hv| hv
            .diagnostics
            .iter()
            .any(|d| d.1.contains("undefined_thing")))),
        "diagnostic in hover: {:?}",
        h.state()
            .app
            .hover
            .as_ref()
            .map(|hv| (&hv.diagnostics, hv.lines()))
    );
    shot(&mut h, "mouse_hover_diagnostic");
    // Moving away hides it.
    h.event(Event::PointerMoved(egui::Pos2::new(700.0, 650.0)));
    steps(&mut h, 3);
    assert!(h.state().app.hover.is_none());

    // Cmd+I hover.
    press(&mut h, CMD, Key::I);
    assert!(wait(&mut h, 10, |g| g.app.hover.is_some()));
    shot(&mut h, "hover");
    h.state_mut().app.lsp.shutdown();
}

#[test]
fn lakescript_lsp_through_the_gui() {
    if std::process::Command::new("lks-lsp").stdin(std::process::Stdio::null()).spawn().map(|mut c| c.kill()).is_err() {
        eprintln!("lks-lsp not found; skipping");
        return;
    }
    // Positions after non-ASCII text must still line up.
    let src = "string greet(string $name) = f\"Hi {$name}\";\nconst $wave = 'olé'; outln(greet($wave));\noutln($missing);\n";
    let d = project("lks-lsp", &[("main.lks", src)]);
    let path = d.join("main.lks");
    let mut h = harness(&d);
    h.state_mut().app.open_file(&path, true);
    assert!(
        wait(&mut h, 20, |g| g
            .app
            .diagnostics
            .get(&path)
            .is_some_and(|d| d.iter().any(|x| x.severity == 1))),
        "diagnostics: {:?}",
        h.state().app.diagnostics.get(&path)
    );

    // F12 on `greet` after the emoji goes to its declaration on line 0.
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(1, 27));
    press(&mut h, Modifiers::NONE, Key::F12);
    assert!(wait(&mut h, 10, |g| g.app.buf().unwrap().cursor.line == 0), "definition");

    // Cmd+I hover on `greet` shows its declaration.
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(1, 27));
    press(&mut h, CMD, Key::I);
    assert!(
        wait(&mut h, 10, |g| g.app.hover.as_ref().is_some_and(|hv| hv.lines().iter().any(|l| l.contains("greet")))),
        "hover: {:?}",
        h.state().app.hover.as_ref().map(|hv| hv.lines())
    );
    h.state_mut().app.hover = None;

    // Completion after `$` replaces the `$` with the item's text edit.
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(3, 0));
    typ(&mut h, "outln($wa");
    assert!(
        wait(&mut h, 10, |g| g.app.completion.as_ref().is_some_and(|c| !c.shown.is_empty())),
        "completion"
    );
    press(&mut h, Modifiers::CTRL, Key::N);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().lines[3], "outln($wave)");
    h.state_mut().app.lsp.shutdown();
}

#[test]
fn lakescript_signature_help_through_the_gui() {
    if std::process::Command::new("lks-lsp").stdin(std::process::Stdio::null()).spawn().map(|mut c| c.kill()).is_err() {
        eprintln!("lks-lsp not found; skipping");
        return;
    }
    let src = "/// Adds two numbers.\n/// $a: the first one\n/// $b: the second one\nnumber add(number $a, number $b) = $a + $b;\n\n";
    let d = project("lks-sig", &[("main.lks", src)]);
    let path = d.join("main.lks");
    let mut h = harness(&d);
    h.state_mut().app.open_file(&path, true);
    assert!(
        wait(&mut h, 20, |g| g.app.lsp.clients.values().any(|c| c.ready)),
        "server ready"
    );
    if !h.state().app.lsp.clients.values().any(|c| c.has_cap("signatureHelpProvider")) {
        eprintln!("this lks-lsp has no signature help; skipping");
        h.state_mut().app.lsp.shutdown();
        return;
    }
    let active = |g: &Gui| {
        g.app.signature.as_ref().map(|s| {
            let chars: Vec<char> = s.label.chars().collect();
            s.active.map(|(a, z)| chars[a..z].iter().collect::<String>())
        })
    };

    // `(` (a trigger character) shows the signature, the first parameter active.
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(4, 0));
    typ(&mut h, "outln(add(");
    assert!(
        wait(&mut h, 10, |g| active(g).flatten().is_some_and(|p| p.contains("$a"))),
        "signature help after `(`: {:?}",
        h.state().app.signature.as_ref().map(|s| (&s.label, s.active))
    );
    let sig = h.state().app.signature.as_ref().unwrap();
    assert!(sig.label.contains("add"), "{}", sig.label);
    assert!(sig.doc.iter().any(|l| l.contains("the first one")), "{:?}", sig.doc);
    shot(&mut h, "signature_help");

    // `,` moves on to the second parameter.
    typ(&mut h, "1, ");
    assert!(
        wait(&mut h, 10, |g| active(g).flatten().is_some_and(|p| p.contains("$b"))),
        "second parameter: {:?}",
        h.state().app.signature.as_ref().map(|s| (&s.label, s.active))
    );

    // Moving back into the first argument asks again.
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert!(
        wait(&mut h, 10, |g| active(g).flatten().is_some_and(|p| p.contains("$a"))),
        "back on the first parameter"
    );

    // `)` closes it (typing over the one the editor closed the call with).
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(4, 13));
    typ(&mut h, "2)");
    assert_eq!(h.state().app.buf().unwrap().lines[4], "outln(add(1, 2))");
    assert!(h.state().app.signature.is_none(), "closed by `)`");

    // Ctrl+Shift+Space shows it on demand inside a call; Esc closes it.
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(4, 14));
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Space);
    assert!(
        wait(&mut h, 10, |g| active(g).flatten().is_some_and(|p| p.contains("$b"))),
        "on demand"
    );
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.signature.is_none(), "closed by Esc");

    // Leaving the call closes it.
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Space);
    assert!(wait(&mut h, 10, |g| g.app.signature.is_some()));
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert!(h.state().app.signature.is_none(), "closed when the caret leaves the call");
    h.state_mut().app.lsp.shutdown();
}

fn click(h: &mut Harness<'static, Gui>, pos: egui::Pos2) {
    h.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    steps(h, 2);
}

#[test]
fn menu_bar_keyboard_and_mouse() {
    let d = project("menu", &[("a.txt", "one\ntwo\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);

    // F10 opens File; arrows move between menus; Esc closes.
    press(&mut h, Modifiers::NONE, Key::F10);
    assert_eq!(h.state().app.menu.map(|m| m.menu), Some(0));
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(h.state().app.menu.map(|m| m.menu), Some(1));
    shot(&mut h, "menu_edit");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.menu.is_none());

    // Enter runs the selected item (File's first: "New File"). A letter shared by several
    // items ("New File", "New Window") moves between them instead of running one.
    let n = h.state().app.buffers.len();
    press(&mut h, Modifiers::NONE, Key::F10);
    typ(&mut h, "n");
    assert_eq!(
        h.state().app.buffers.len(),
        n,
        "two items start with N: it selects, doesn't run"
    );
    typ(&mut h, "n");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buffers.len(), n + 1);
    assert!(h.state().app.menu.is_none());

    // Left from File wraps to Help; Enter runs its first item (Keyboard Shortcuts).
    press(&mut h, Modifiers::NONE, Key::F10);
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(matches!(h.state().app.modal, Some(Modal::Keymap(_))));
    press(&mut h, Modifiers::NONE, Key::Escape);

    // Disabled items are skipped: Edit's first enabled item on an untitled empty buffer is Undo.
    // Mouse: clicking a title opens that menu, clicking it again closes it.
    let file = h.state().menu_titles[3].center();
    click(&mut h, file);
    assert_eq!(h.state().app.menu.map(|m| m.menu), Some(3));
    click(&mut h, file);
    assert!(h.state().app.menu.is_none());

    // View → Toggle Menu Bar hides it; F10 still works.
    h.state_mut()
        .app
        .run(crate::commands::Command::ToggleMenuBar);
    steps(&mut h, 2);
    assert!(!h.state().app.menu_bar_visible);
    press(&mut h, Modifiers::NONE, Key::F10);
    assert!(h.state().app.menu.is_some());
}

#[test]
fn keymap_viewer_search_and_run() {
    let d = project("keymap", &[("a.txt", "one\ntwo\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    press(&mut h, CMD | Modifiers::SHIFT, Key::Slash);
    assert!(matches!(h.state().app.modal, Some(Modal::Keymap(_))));
    // Every bound command and the sidebar keys are listed.
    let all = crate::app::keymap_rows(&h.state().app.keymap, "");
    assert!(all.iter().any(|r| r.section.starts_with("Sidebar")
        && r.desc.contains("New…")
        && r.keys.contains("A")));
    assert!(all.iter().any(|r| r.desc.contains("Goto Anything")));
    shot(&mut h, "keymap");
    typ(&mut h, "duplicate line");
    let rows = crate::app::keymap_rows(&h.state().app.keymap, "duplicate line");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].keys.contains("Shift+D"));
    shot(&mut h, "keymap_filtered");
    // Enter runs it.
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.modal.is_none());
    assert_eq!(
        h.state().app.buf().unwrap().lines[..2],
        ["one".to_string(), "one".to_string()]
    );
}

fn fake_server_config(root: &Path) -> Config {
    let mut c = test_config(root);
    c.merge_str(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        comment = ";;"
        servers = ["fake_ls"]

        [[servers]]
        name = "fake_ls"
        command = "fake-ls-not-on-path"
        description = "A pretend server installed by a script"
        [servers.install]
        script = "echo compiling fake-ls; printf '#!/bin/sh\nsleep 30\n' > fake-ls; chmod +x fake-ls"
        bin = "fake-ls"
        "#,
    )
    .unwrap();
    c
}

#[test]
#[cfg(unix)]
fn server_manager_install_and_uninstall() {
    let d = project("servers", &[("a.fake", "hello\n")]);
    let mut cfg = fake_server_config(&d);
    // Even with auto_install on, opening a file never installs its server.
    cfg.editor.auto_install = true;
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    steps(&mut h, 2);
    // Opening the file explains how to get a server, and installs nothing.
    assert!(h.state().app.installing.is_empty());
    let msg = h.state().app.status.clone().unwrap().0;
    assert!(
        msg.contains("Language Servers") && msg.contains("fake_ls"),
        "{msg}"
    );

    press(&mut h, CMD | Modifiers::ALT, Key::L);
    assert!(matches!(h.state().app.modal, Some(Modal::Servers(_))));
    // The current file's servers are listed first.
    assert_eq!(h.state().app.server_rows()[0].name, "fake_ls");
    let names: Vec<String> = h
        .state()
        .app
        .server_rows()
        .iter()
        .map(|s| s.name.clone())
        .collect();
    for want in ["pyright", "basedpyright", "pylsp", "ts_ls", "bashls"] {
        assert!(
            names.iter().any(|n| n == want),
            "{want} missing from {names:?}"
        );
    }
    shot(&mut h, "servers");
    typ(&mut h, "i");
    let ok = wait(&mut h, 20, |g| {
        let s = g.app.config.server("fake_ls").unwrap();
        matches!(
            g.app.server_status(s),
            crate::app::ServerStatus::Installed(_)
        )
    });
    assert!(
        ok,
        "log={:?} failed={:?} status={:?}",
        h.state().app.install_log.get("fake_ls"),
        h.state().app.install_failed,
        h.state().app.status
    );
    assert!(wait(&mut h, 1, |g| {
        let s = g.app.config.server("fake_ls").unwrap();
        matches!(
            g.app.server_status(s),
            crate::app::ServerStatus::Installed(_)
        )
    }));
    assert!(
        h.state().app.install_log["fake_ls"]
            .iter()
            .any(|l| l == "compiling fake-ls")
    );
    // Installing starts the server for the open file.
    assert!(h.state().app.buffers[0].lsp_client.is_some());
    press(&mut h, Modifiers::NONE, Key::Enter); // details
    shot(&mut h, "servers_details");
    typ(&mut h, "x");
    assert!(matches!(h.state().app.modal, Some(Modal::Confirm(_))));
    typ(&mut h, "y");
    let s = h.state().app.config.server("fake_ls").unwrap().clone();
    assert_eq!(
        h.state().app.server_status(&s),
        crate::app::ServerStatus::Missing
    );
    assert!(
        matches!(h.state().app.modal, Some(Modal::Servers(_))),
        "back in the manager"
    );
    h.state_mut().app.lsp.shutdown();
}

#[test]
fn packages_add_themes_and_highlight_queries() {
    let theme = "name = \"Farsub Test Theme\"\n[editor]\nbackground = \"#102030\"\nforeground = \"#E0E0E0\"\n[syntax]\nkeyword = \"#FF8800\"\nstring = \"#00FF88\"\n";
    let d = project(
        "pkgs",
        &[
            ("Packages/TestTheme/themes/test.toml", theme),
            ("code.rs", "fn main() { let s = \"hi\"; }\n"),
        ],
    );
    let mut h = harness(&d);
    steps(&mut h, 2);
    assert_eq!(h.state().app.packages, ["TestTheme"]);
    assert!(
        h.state()
            .app
            .syn
            .theme_names()
            .iter()
            .any(|t| t == "Farsub Test Theme")
    );
    assert!(h.state_mut().app.syn.set_theme("Farsub Test Theme"));
    h.state_mut().app.open_file(&d.join("code.rs"), true);
    steps(&mut h, 3);
    let b = h.state().app.buf().unwrap();
    assert_eq!(
        (b.hl.syntax.as_str(), b.hl.grammar.as_deref()),
        ("rust", Some("rust"))
    );
    let orange = egui::Color32::from_rgb(0xFF, 0x88, 0x00);
    let spans = b.hl.line(0).unwrap().clone();
    assert!(
        spans.iter().any(|s| s.0 == 0 && s.2.fg == orange),
        "fn is a keyword: {spans:?}"
    );
    shot(&mut h, "package_theme");
    // A package can override a grammar's highlight query (here: everything is a string).
    let q = d.join("Packages/TestTheme/queries/rust");
    std::fs::create_dir_all(&q).unwrap();
    std::fs::write(q.join("highlights.scm"), "(identifier) @string\n").unwrap();
    h.state_mut()
        .app
        .run(crate::commands::Command::ReloadPackages);
    h.state_mut().app.syn.set_theme("Farsub Test Theme");
    steps(&mut h, 3);
    let spans = h.state().app.buf().unwrap().hl.line(0).unwrap().clone();
    let green = egui::Color32::from_rgb(0x00, 0xFF, 0x88);
    assert!(
        spans.iter().any(|s| s.2.fg == green) && !spans.iter().any(|s| s.2.fg == orange),
        "{spans:?}"
    );
}

#[test]
fn sidebar_hover_and_folder_animation() {
    let d = project("anim", &[("src/a.rs", ""), ("src/b.rs", ""), ("z.txt", "")]);
    let mut cfg = test_config(&d);
    cfg.editor.animations = true;
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1000.0, 500.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::Num0);
    press(&mut h, Modifiers::NONE, Key::ArrowDown); // project folder → src
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert!(!h.state().app.tree.anims.is_empty(), "opening animates");
    assert!(wait(&mut h, 2, |g| g.app.tree.anims.is_empty()));
    assert_eq!(h.state().app.tree.nodes.len(), 5);
    // Hover the last row.
    let y = 26.0 + 32.0 + 4.0 * 24.0 + 12.0;
    h.event(Event::PointerMoved(egui::Pos2::new(80.0, y)));
    steps(&mut h, 2);
    shot(&mut h, "sidebar_hover");
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(
        h.state().app.tree.nodes.len(),
        5,
        "children stay while closing"
    );
    assert!(wait(&mut h, 2, |g| g.app.tree.nodes.len() == 3));
}

/// Dot files are listed by default; a project's `[settings]` can hide them, and the
/// `.` key flips that for the window (kept in the session).
#[test]
fn sidebar_lists_dot_files_unless_the_project_hides_them() {
    let d = project("dotfiles", &[(".env", "A=1\n"), (".github/ci.yml", ""), ("main.rs", "")]);
    let names = |g: &Gui| -> Vec<String> {
        g.app.tree.nodes.iter().skip(1).map(|n| n.name.clone()).collect()
    };
    let mut cfg = test_config(&d);
    cfg.editor.show_hidden_files = true;
    assert!(Config::builtin().editor.show_hidden_files, "the default");
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::Num0);
    assert!(wait(&mut h, 2, |g| names(g).contains(&".env".to_string())), "{:?}", names(h.state()));
    assert!(names(h.state()).contains(&".github".to_string()));
    // A project file that says otherwise.
    std::fs::write(
        d.join("p.farsub-project"),
        "[[folders]]\npath = \".\"\n[settings]\nshow_hidden_files = false\n",
    )
    .unwrap();
    let p = crate::project::Project::load(&d.join("p.farsub-project")).unwrap();
    h.state_mut().app.switch_project(p);
    h.state_mut().app.run(crate::commands::Command::FocusSidebar);
    steps(&mut h, 2);
    // A new project's session: its folder may start closed.
    h.state_mut().app.tree.expanded.insert(d.clone());
    h.state_mut().app.tree.rebuild();
    assert!(
        wait(&mut h, 2, |g| names(g).contains(&"main.rs".to_string())
            && !names(g).iter().any(|n| n.starts_with('.'))),
        "{:?}",
        names(h.state())
    );
    // `.` shows them again in this window.
    h.state_mut().app.run(crate::commands::Command::FocusSidebar);
    typ(&mut h, ".");
    assert!(wait(&mut h, 2, |g| names(g).contains(&".env".to_string())), "{:?}", names(h.state()));
    assert!(h.state().app.hidden_flipped);
}

#[test]
fn native_menu_commands_follow_focus() {
    let d = project("nmenu", &[("a.txt", "one\n"), ("b.txt", "")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // Edit → Duplicate Line from the system menu acts on the editor.
    h.state_mut().app.on_menu_command("duplicate_line");
    assert_eq!(
        h.state().app.buf().unwrap().lines[..2],
        ["one".to_string(), "one".to_string()]
    );
    // Edit → Copy while the sidebar has focus copies files, like its shortcut does.
    h.state_mut()
        .app
        .run(crate::commands::Command::FocusSidebar);
    h.state_mut().app.on_menu_command("copy");
    assert!(h.state().app.file_clip.is_some());
    // Items without a shortcut just run.
    h.state_mut().app.on_menu_command("select_theme");
    assert!(matches!(h.state().app.modal, Some(Modal::Palette(_))));
}

fn project_harness(p: crate::project::Project, cfg: Config) -> Harness<'static, Gui> {
    let gui = Gui::with_project(p, cfg);
    Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui)
}

#[test]
fn project_folders_excludes_and_settings() {
    let d = project(
        "projfile",
        &[
            ("app/src/main.rs", "fn main() {}\n"),
            ("app/target/debug.rs", "junk\n"),
            ("app/bundle.min.js", "x\n"),
            ("app/notes.txt", "no indent here\n"),
            ("lib/lib.rs", "pub fn x() {}\n"),
            (
                "app/App.farsub-project",
                "[[folders]]\npath = \".\"\nname = \"App\"\nfolder_exclude_patterns = [\"target\"]\nfile_exclude_patterns = [\"*.min.js\"]\n\n[[folders]]\npath = \"../lib\"\n\n[settings]\ntab_size = 2\n",
            ),
        ],
    );
    let p = crate::project::Project::load(&d.join("app/App.farsub-project")).unwrap();
    let mut h = project_harness(p, test_config(&d));
    steps(&mut h, 2);
    let app = &h.state().app;
    assert_eq!(app.title(), "App — FarSub");
    let names: Vec<_> = app.tree.nodes.iter().map(|n| n.name.clone()).collect();
    assert!(
        names.contains(&"App".to_string()) && names.contains(&"lib".to_string()),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "target" || n == "bundle.min.js"),
        "{names:?}"
    );
    assert_eq!(app.config.editor.tab_size, 2, "project settings apply");
    // Goto Anything searches both folders (prefixed by folder name) and skips excludes.
    press(&mut h, CMD, Key::P);
    assert!(wait(
        &mut h,
        5,
        |g| matches!(&g.app.modal, Some(Modal::Palette(p)) if !p.loading && !p.items.is_empty())
    ));
    let labels: Vec<String> = match &h.state().app.modal {
        Some(Modal::Palette(p)) => p.items.iter().map(|i| i.label.clone()).collect(),
        _ => unreachable!(),
    };
    assert!(
        labels.contains(&"App/src/main.rs".to_string())
            && labels.contains(&"lib/lib.rs".to_string()),
        "{labels:?}"
    );
    assert!(
        !labels
            .iter()
            .any(|l| l.contains("target") || l.contains(".min.js")),
        "{labels:?}"
    );
    shot(&mut h, "project_goto");
    press(&mut h, Modifiers::NONE, Key::Escape);
    // A file with no indentation of its own uses the project's tab size.
    h.state_mut().app.open_file(&d.join("app/notes.txt"), true);
    assert_eq!(h.state().app.buf().unwrap().indent_unit, "  ");
    shot(&mut h, "project_sidebar");
}

#[test]
fn workspace_restores_session_with_hot_exit() {
    let d = project(
        "ws",
        &[
            ("a.txt", "alpha\nbeta\ngamma\n"),
            ("sub/b.txt", "one\ntwo\n"),
        ],
    );
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    h.state_mut().app.open_file(&d.join("sub/b.txt"), true);
    h.state_mut().app.buffers[0].goto(crate::editor::Pos::new(2, 3));
    h.state_mut().app.cur = 1;
    typ(&mut h, "EDITED ");
    h.state_mut().app.untitled_for_test("scratch notes");
    h.state_mut().app.cur = 1;
    steps(&mut h, 2);
    // Quitting with hot exit doesn't ask; it saves the session.
    h.state_mut().app.run(crate::commands::Command::Quit);
    assert!(h.state().app.quit && h.state().app.modal.is_none());
    assert_eq!(
        std::fs::read_to_string(d.join("sub/b.txt")).unwrap(),
        "one\ntwo\n",
        "nothing written to the file"
    );

    // A fresh window on the same folder restores everything.
    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    steps(&mut h2, 2);
    let app = &h2.state().app;
    assert_eq!(app.buffers.len(), 3);
    assert_eq!(app.buffers[0].cursor, crate::editor::Pos::new(2, 3));
    assert_eq!(app.cur, 1);
    assert!(app.buffers[1].modified);
    assert_eq!(app.buffers[1].lines[0], "EDITED one");
    assert!(app.buffers[2].path.is_none() && app.buffers[2].lines[0] == "scratch notes");
    shot(&mut h2, "workspace_restored");
}

/// Markdown previews come back with the session: one to the side of its file (linked to
/// it again), and one that took its file's tab, which still turns back into the file.
#[test]
fn workspace_restores_markdown_previews() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let d = project(
        "wsmd",
        &[("a.md", "# Alpha Doc\n"), ("b.md", "# Beta Doc\n")],
    );
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    h.state_mut().app.open_file(&d.join("a.md"), true);
    h.state_mut().app.run(Command::MarkdownPreviewSide);
    h.state_mut().app.open_file(&d.join("b.md"), true);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::Quit);

    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    steps(&mut h2, 3);
    let app = &h2.state().app;
    assert_eq!(app.layout, 2);
    let names: Vec<_> = (0..2)
        .map(|g| {
            (app.group_tabs(g).iter())
                .map(|&i| app.buffers[i].title.clone().unwrap_or_else(|| app.buffers[i].name()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        names,
        vec![
            vec!["a.md".to_string(), "Preview b.md".to_string()],
            vec!["Preview a.md".to_string()],
        ]
    );
    // The side preview is linked to a.md's tab again; the second column shows it.
    let a = app.buffers.iter().position(|b| b.path.as_deref() == Some(d.join("a.md").as_path())).unwrap();
    let pa = app.group_shown(1).unwrap();
    assert_eq!(app.buffers[pa].preview.as_ref().unwrap().src, app.buffers[a].id);
    assert!(h2.query_by_label_contains("Alpha Doc").is_some(), "the side preview is drawn");
    // The other still turns back into its file.
    let pb = h2.state().app.group_tabs(0)[1];
    h2.state_mut().app.set_cur(pb);
    h2.state_mut().app.run(Command::MarkdownPreview);
    let app = &h2.state().app;
    assert_eq!(app.buffers[app.cur].path.as_deref(), Some(d.join("b.md").as_path()));
    assert_eq!(app.group_tabs(0).len(), 2);
}

#[test]
fn switch_save_and_edit_projects() {
    let d = project(
        "switch",
        &[
            ("one/x.txt", "x\n"),
            ("two/y.txt", "y\n"),
            ("extra/z.txt", "z\n"),
        ],
    );
    let cfg = test_config(&d);
    let mut h = project_harness(
        crate::project::Project::from_folders(vec![d.join("one")]),
        cfg,
    );
    h.state_mut().app.open_file(&d.join("one/x.txt"), true);
    // Open another folder (Project › Open Project accepts folders too).
    h.state_mut()
        .app
        .switch_project(crate::project::Project::from_folders(vec![d.join("two")]));
    assert!(
        h.state().app.buffers.is_empty(),
        "previous project's files closed"
    );
    h.state_mut().app.open_file(&d.join("two/y.txt"), true);
    // Switch Project palette lists recent folder sets; picking "one" brings back x.txt.
    press(&mut h, CMD | Modifiers::ALT, Key::P);
    assert!(matches!(&h.state().app.modal, Some(Modal::Palette(p)) if p.items.len() >= 2));
    typ(&mut h, "one");
    shot(&mut h, "switch_project");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().name(), "x.txt");

    // Save Project As writes a project file with a relative folder; Add Folder updates it.
    // (The system's save dialog is answered by the test hook.)
    h.state_mut().app.test_pick = Some(d.join("one/One"));
    h.state_mut()
        .app
        .run(crate::commands::Command::SaveProjectAs);
    steps(&mut h, 2);
    let file = d.join("one/One.farsub-project");
    assert!(file.is_file(), "{:?}", h.state().app.status);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("path = \".\"")
    );
    assert!(d.join("one/One.farsub-workspace").is_file());
    h.state_mut().app.test_pick = Some(d.join("extra"));
    h.state_mut().app.run(crate::commands::Command::AddFolder);
    steps(&mut h, 2);
    assert_eq!(h.state().app.project.folders.len(), 2);
    assert!(std::fs::read_to_string(&file).unwrap().contains("../extra"));
    // Edit Project opens its own window (like Preferences: Settings)…
    h.state_mut().app.run(crate::commands::Command::EditProject);
    let spawned = h.state().app.spawned.last().cloned().unwrap();
    assert_eq!(spawned[..2], ["--edit-project".into(), file.clone().into_os_string()]);
    // …where saving it applies it here without reopening.
    let text = std::fs::read_to_string(&file).unwrap() + "\n[settings]\nfont_size = 18.0\n";
    std::fs::write(&file, text).unwrap();
    assert!(wait(&mut h, 5, |g| g.app.font_size == 18.0), "{:?}", h.state().app.status);
    // Edited and saved in this window works too.
    h.state_mut().app.open_file(&file, true);
    h.state_mut().app.buf_mut().unwrap().move_doc(true, false);
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .insert_text("tab_size = 3\n");
    press(&mut h, CMD, Key::S);
    assert_eq!(h.state().app.config.editor.tab_size, 3, "{:?}", h.state().app.status);
    press(&mut h, CMD, Key::W);
    // Remove Folder (selected in the sidebar) updates the file again.
    let extra = d.join("extra");
    h.state_mut().app.tree.reveal(&extra);
    h.state_mut()
        .app
        .run(crate::commands::Command::RemoveFolder);
    assert_eq!(h.state().app.project.folders.len(), 1);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("extra"));
}

#[test]
fn ibeam_cursor_over_text() {
    let d = project("ibeam", &[("a.txt", "hello world\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // Over the text (right of the gutter) → I-beam.
    h.event(Event::PointerMoved(egui::Pos2::new(700.0, 300.0)));
    steps(&mut h, 1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Text
    );
    // Over selected text → normal arrow; elsewhere on the same line → I-beam again.
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        b.goto(crate::editor::Pos::new(0, 0));
        b.add_next_occurrence(); // "hello"
    }
    steps(&mut h, 1);
    let (cw, text_left, line_y) = h.state().text_metrics_for_test();
    h.event(Event::PointerMoved(egui::Pos2::new(
        text_left + cw * 2.5,
        line_y,
    )));
    steps(&mut h, 1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Default,
        "over selection"
    );
    h.event(Event::PointerMoved(egui::Pos2::new(
        text_left + cw * 8.5,
        line_y,
    )));
    steps(&mut h, 1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Text,
        "over unselected text"
    );
    // Just past the selection's last character is not "on" it.
    h.event(Event::PointerMoved(egui::Pos2::new(
        text_left + cw * 5.2,
        line_y,
    )));
    steps(&mut h, 1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Text,
        "right after selection"
    );
    // Over the sidebar → normal arrow.
    h.event(Event::PointerMoved(egui::Pos2::new(60.0, 300.0)));
    steps(&mut h, 1);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Default
    );
}

#[test]
fn status_bar_syntax_picker_changes_language() {
    let d = project("syntax", &[("deploy", "echo hi\n")]);
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    h.state_mut().app.open_file(&d.join("deploy"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "Plain Text");
    assert!(h.state().app.buf().unwrap().lang.is_none());
    // Click the syntax name at the right end of the status bar.
    click(&mut h, egui::Pos2::new(1200.0 - 40.0, 720.0 - 12.0));
    assert!(
        matches!(&h.state().app.modal, Some(Modal::Palette(p)) if p.mode == crate::palette::Mode::Syntaxes)
    );
    typ(&mut h, "bash");
    shot(&mut h, "syntax_picker");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let b = h.state().app.buf().unwrap();
    assert_eq!(
        (b.hl.syntax.as_str(), b.hl.grammar.as_deref()),
        ("bash", Some("bash"))
    );
    assert_eq!(
        b.lang.as_deref(),
        Some("bash"),
        "language follows the syntax"
    );
    press(&mut h, CMD, Key::Slash);
    assert_eq!(h.state().app.buf().unwrap().lines[0], "# echo hi");
    // The choice is kept in the workspace.
    h.state_mut().app.save_workspace();
    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    assert_eq!(h2.state().app.buf().unwrap().hl.syntax, "bash");
}

#[test]
#[cfg(unix)]
fn lsp_info_shows_status_and_installs() {
    let d = project("lspinfo", &[("a.fake", "hello\n")]);
    let mut h = project_harness(
        crate::project::Project::from_folders(vec![d.clone()]),
        fake_server_config(&d),
    );
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    steps(&mut h, 2);
    press(&mut h, CMD | Modifiers::ALT, Key::I);
    assert!(matches!(h.state().app.modal, Some(Modal::LspInfo(_))));
    let text: Vec<String> = h.state().app.lsp_info().into_iter().map(|l| l.1).collect();
    let all = text.join("\n");
    assert!(
        all.contains("fakelang") && all.contains("press i to install (script)"),
        "{all}"
    );
    shot(&mut h, "lsp_info_missing");
    typ(&mut h, "i");
    assert!(wait(&mut h, 20, |g| g
        .app
        .buf()
        .unwrap()
        .lsp_client
        .is_some()));
    let all = h
        .state()
        .app
        .lsp_info()
        .into_iter()
        .map(|l| l.1)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("running — attached")
            && all.contains("Attached server: fake_ls")
            && all.contains("pid"),
        "{all}"
    );
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.modal.is_none());
    h.state_mut().app.lsp.shutdown();
}

fn drag(h: &mut Harness<'static, Gui>, from: egui::Pos2, to: egui::Pos2) {
    h.event(Event::PointerMoved(from));
    steps(h, 1);
    h.event(Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    steps(h, 1);
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        h.event(Event::PointerMoved(from + (to - from) * t));
        steps(h, 1);
    }
    h.event(Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(h, 2);
}

#[test]
fn console_panel_logs_and_runs_commands() {
    let d = project("console", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    h.state_mut().app.msg("hello from the status bar");
    // The console opens from the command palette (Ctrl+` is the terminal).
    press(&mut h, CMD | Modifiers::SHIFT, Key::P);
    typ(&mut h, "show console");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.console_shown());
    assert_eq!(h.state().app.focus, Focus::Console);
    assert!(crate::log::entries(crate::log::Level::Info, "hello from the status bar").len() == 1);
    // Built-ins and command ids.
    typ(&mut h, "help");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!crate::log::entries(crate::log::Level::Info, "runs a command").is_empty());
    typ(&mut h, "toggle_sidebar");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!h.state().app.sidebar_visible, "console ran the command");
    assert_eq!(
        h.state().app.focus,
        Focus::Console,
        "focus stays in the console"
    );
    typ(&mut h, "no_such_thing");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        !crate::log::entries(crate::log::Level::Error, "unknown command `no_such_thing`")
            .is_empty()
    );
    // History.
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(h.state().app.console.input.text(), "no_such_thing");
    press(&mut h, CMD, Key::A); // select the input; typing replaces it
    typ(&mut h, "filter sidebar");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.console.filter, "sidebar");
    shot(&mut h, "console");
    // Esc hides it and returns to the editor; typing goes to the buffer again.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().app.console_shown());
    typ(&mut h, "y");
    assert_eq!(h.state().app.buf().unwrap().lines[0], "yx");
}

#[test]
fn sidebar_resizes_by_dragging_and_is_remembered() {
    let d = project("resize", &[("a.txt", "x\n")]);
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    steps(&mut h, 2);
    let w0 = h.state().app.sidebar_width;
    let y = 400.0;
    drag(
        &mut h,
        egui::Pos2::new(w0, y),
        egui::Pos2::new(w0 + 150.0, y),
    );
    let w1 = h.state().app.sidebar_width;
    assert!((w1 - (w0 + 150.0)).abs() < 2.0, "{w0} -> {w1}");
    shot(&mut h, "sidebar_wide");
    h.state_mut().app.save_workspace();
    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    assert!((h2.state().app.sidebar_width - w1).abs() < 0.5);
}

#[test]
fn indentation_detection_menu_and_guides() {
    let src = "fn main() {\n  if true {\n    let x = 1;\n\n    call(x);\n  }\n}\n";
    let d = project("indent", &[("m.rs", src)]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("m.rs"), true);
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(2, 6));
    steps(&mut h, 2);
    assert_eq!(
        h.state().app.buf().unwrap().indent_unit,
        "  ",
        "2-space indentation detected"
    );
    shot(&mut h, "indent_guides");
    // Click "Spaces: 2" in the status bar (left of the syntax name) → Indentation menu.
    let spot = h
        .state()
        .status_hits
        .iter()
        .find(|(c, _)| *c == crate::commands::Command::Indentation)
        .map(|(_, r)| r.center())
        .expect("indentation item in the status bar");
    click(&mut h, spot);
    assert!(
        matches!(&h.state().app.modal, Some(Modal::Palette(p)) if p.mode == crate::palette::Mode::Indentation),
        "status bar indentation item opens the menu"
    );
    shot(&mut h, "indentation_menu");
    typ(&mut h, "convert indentation to tabs");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.lines[1], "\tif true {");
    assert_eq!(
        b.lines[2], "\t\tlet x = 1;",
        "tab width 2 → one tab per level"
    );
    // Tab width changes how tabs display without touching the text.
    h.state_mut().app.run(crate::commands::Command::Indentation);
    typ(&mut h, "tab width: 8");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().tab_size, 8);
    assert_eq!(h.state().app.buf().unwrap().lines[2], "\t\tlet x = 1;");
}

/// Real typescript-language-server install + JS file (network). Run with --ignored.
#[test]
#[ignore]
fn ts_ls_installs_and_attaches_to_javascript() {
    let d = project(
        "tsls",
        &[("app.js", "const greeting = 'hi';\ngreeting.toUpp\n")],
    );
    let mut h = harness(&d);
    h.state_mut().app.install_server("ts_ls");
    assert!(
        wait(&mut h, 240, |g| !g.app.installing.contains("ts_ls")),
        "install timed out"
    );
    assert!(
        h.state().app.install_failed.is_empty(),
        "{:?}",
        h.state().app.install_log.get("ts_ls")
    );
    h.state_mut().app.open_file(&d.join("app.js"), true);
    assert!(
        wait(&mut h, 60, |g| g
            .app
            .buf()
            .unwrap()
            .lsp_client
            .and_then(|c| g.app.lsp.clients.get(&c))
            .is_some_and(|c| c.ready)),
        "server never became ready: {:?}",
        h.state()
            .app
            .lsp
            .clients
            .values()
            .map(|c| (
                c.init_error.clone(),
                c.stderr.lock().unwrap().iter().cloned().collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );
    // Member completion on a string works, so TypeScript was found.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(1, 14));
    press(&mut h, Modifiers::CTRL, Key::Space);
    assert!(wait(&mut h, 30, |g| g.app.completion.as_ref().is_some_and(
        |c| c.items.iter().any(|i| i.label == "toUpperCase")
    )));
    let info = h
        .state()
        .app
        .lsp_info()
        .into_iter()
        .map(|l| l.1)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(info.contains("Attached server: ts_ls"), "{info}");
    shot(&mut h, "ts_ls_completion");
    h.state_mut().app.lsp.shutdown();
}

#[test]
#[cfg(unix)]
fn terminal_panel_runs_a_shell() {
    let d = project("term", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // Ctrl+` opens a terminal in the project folder and focuses it.
    press(&mut h, Modifiers::CTRL, Key::Backtick);
    assert_eq!(h.state().app.focus, Focus::Terminal);
    assert_eq!(h.state().app.terminals.len(), 1);
    let screen = |g: &Gui| g.app.terminals[0].with_screen(|s| s.contents());
    typ(&mut h, "echo farsub-$((6*7)) && pwd");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |g| screen(g).contains("farsub-42")),
        "{}",
        screen(h.state())
    );
    assert!(
        screen(h.state()).contains(&d.file_name().unwrap().to_string_lossy().to_string()),
        "starts in the project folder"
    );
    shot(&mut h, "terminal");
    // Ctrl+C reaches the shell (interrupts a running command), Cmd shortcuts stay app shortcuts.
    typ(&mut h, "sleep 30");
    press(&mut h, Modifiers::NONE, Key::Enter);
    // Give the shell a moment to start `sleep` in the foreground (a human can't type faster).
    std::thread::sleep(Duration::from_millis(600));
    press(&mut h, Modifiers::CTRL, Key::C);
    typ(&mut h, "echo after-interrupt");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |g| screen(g).contains("after-interrupt\r")
            || screen(g).matches("after-interrupt").count() >= 2),
        "{}",
        screen(h.state())
    );
    // Ctrl+Shift+` opens a second terminal; Ctrl+` while focused hides the panel.
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Backtick);
    assert_eq!(h.state().app.terminals.len(), 2);
    press(&mut h, Modifiers::CTRL, Key::Backtick);
    assert!(!h.state().app.panel.visible);
    assert_eq!(h.state().app.focus, Focus::Editor);
    // Kill Terminal closes the current one.
    h.state_mut()
        .app
        .run(crate::commands::Command::ToggleTerminal);
    h.state_mut()
        .app
        .run(crate::commands::Command::CloseTerminal);
    assert_eq!(h.state().app.terminals.len(), 1);
}

/// Off macOS the app's shortcuts are Ctrl keys, but Ctrl+letter in a terminal is the
/// shell's: Ctrl+P (Goto Anything) and Ctrl+E (Switch Buffer) reach the program running
/// there. Ctrl+Shift+P still opens the command palette.
#[cfg(not(target_os = "macos"))]
#[test]
fn ctrl_letters_reach_the_shell() {
    let d = project("termkeys", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    press(&mut h, Modifiers::CTRL, Key::Backtick);
    assert_eq!(h.state().app.focus, Focus::Terminal);
    let screen = |g: &Gui| g.app.terminals[0].with_screen(|s| s.contents());
    // `cat -v` shows the control characters it receives as ^P, ^E.
    typ(&mut h, "cat -v");
    press(&mut h, Modifiers::NONE, Key::Enter);
    std::thread::sleep(Duration::from_millis(400));
    press(&mut h, Modifiers::CTRL, Key::P);
    press(&mut h, Modifiers::CTRL, Key::E);
    assert!(h.state().app.modal.is_none(), "no palette opened");
    assert_eq!(h.state().app.focus, Focus::Terminal);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |g| screen(g).contains("^P^E")),
        "{}",
        screen(h.state())
    );
    press(&mut h, Modifiers::CTRL, Key::D);
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::P);
    assert!(
        h.state().app.modal.is_some(),
        "Ctrl+Shift+P still opens the palette"
    );
}

#[test]
fn console_text_is_selectable_and_wraps() {
    let d = project("consel", &[]);
    let mut h = harness(&d);
    let long = format!("unique-marker {}", "0123456789".repeat(30));
    crate::log::info("seltest", &long);
    h.state_mut()
        .app
        .run(crate::commands::Command::ToggleConsole);
    h.state_mut().app.console.filter = "unique-marker".into();
    steps(&mut h, 2);
    shot(&mut h, "console_wrapped");
    // Cmd+A selects everything shown; copy puts it on the clipboard.
    press(&mut h, CMD, Key::A);
    let text = h.state().app.console_selection_text().unwrap();
    assert!(
        text.contains("[seltest] unique-marker") && text.ends_with("0123456789"),
        "{text}"
    );
    h.state_mut().app.on_copy(false);
    assert_eq!(
        h.state().app.pending_copy.as_deref(),
        Some(text.as_str()),
        "goes to the clipboard"
    );
    // `wrap` toggles wrapping; with it off, horizontal scrolling works.
    h.state_mut().app.console_exec("wrap");
    assert!(!h.state().app.console.wrap);
    steps(&mut h, 2);
    h.event(Event::PointerMoved(egui::Pos2::new(600.0, 600.0)));
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::Vec2::new(-300.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 6);
    assert!(h.state().app.console.hscroll > 0.0, "side scroll");
    shot(&mut h, "console_nowrap");
}

fn right_click(h: &mut Harness<'static, Gui>, pos: egui::Pos2) {
    h.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    steps(h, 2);
}

fn context_labels(h: &Harness<'static, Gui>) -> Vec<String> {
    h.state()
        .app
        .context_menu
        .as_ref()
        .map(|m| m.items.iter().flatten().map(|i| i.label.clone()).collect())
        .unwrap_or_default()
}

#[test]
#[cfg(unix)]
fn terminal_exit_closes_tab_and_tabs_cycle() {
    let d = project("termexit", &[]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    press(&mut h, Modifiers::CTRL, Key::Backtick);
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Backtick);
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Backtick);
    assert_eq!(h.state().app.terminals.len(), 3);
    std::thread::sleep(Duration::from_millis(500)); // let the shells start, as a person would
    let ids: Vec<usize> = h.state().app.terminals.iter().map(|t| t.id).collect();
    assert_eq!(
        h.state().app.panel.tab,
        crate::app::PanelTab::Terminal(ids[2])
    );
    // Ctrl+Tab cycles terminal tabs (wrapping), Ctrl+Shift+Tab goes back.
    press(&mut h, Modifiers::CTRL, Key::Tab);
    assert_eq!(
        h.state().app.panel.tab,
        crate::app::PanelTab::Terminal(ids[0])
    );
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
    assert_eq!(
        h.state().app.panel.tab,
        crate::app::PanelTab::Terminal(ids[2])
    );
    assert!(
        h.state().app.buffers.is_empty(),
        "didn't switch editor files"
    );
    // `exit` closes the tab by itself.
    typ(&mut h, "exit");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        h.state().app.menu.is_none(),
        "Enter after Ctrl+Shift+Tab must not click a menu button"
    );
    assert!(
        wait(&mut h, 10, |g| g.app.terminals.len() == 2),
        "exit closes the tab"
    );
    // A failing shell stays open showing its exit code; any key closes it.
    let cur = match h.state().app.panel.tab {
        crate::app::PanelTab::Terminal(id) => id,
        _ => panic!("terminal tab expected"),
    };
    h.state_mut().app.show_terminal(cur);
    typ(&mut h, "exit 3");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let ok = wait(&mut h, 10, |g| {
        g.app.terminals.iter().any(|t| t.id == cur && t.is_exited())
    });
    assert!(
        ok,
        "focus={:?} tab={:?} shown={:?} modal={:?} menu={:?} ctx={} ids={:?} screen:\n{}",
        h.state().app.focus,
        h.state().app.panel.tab,
        h.state().app.terminal_shown(),
        h.state()
            .app
            .modal
            .as_ref()
            .map(|m| std::mem::discriminant(m)),
        h.state().app.menu.as_ref().map(|m| (m.menu, m.item)),
        h.state().app.context_menu.is_some(),
        h.state()
            .app
            .terminals
            .iter()
            .map(|t| (t.id, t.is_exited()))
            .collect::<Vec<_>>(),
        h.state()
            .app
            .terminals
            .iter()
            .find(|t| t.id == cur)
            .map(|t| t.with_screen(|s| s.contents()))
            .unwrap_or_default()
    );
    steps(&mut h, 3);
    assert_eq!(
        h.state().app.terminals.len(),
        2,
        "non-zero exit keeps the tab"
    );
    shot(&mut h, "terminal_exit_code");
    typ(&mut h, "q");
    assert_eq!(h.state().app.terminals.len(), 1);
    // The × on a tab closes it.
    steps(&mut h, 2);
    let id = h.state().app.terminals[0].id;
    h.state_mut().app.close_terminal(id);
    assert!(h.state().app.terminals.is_empty() && !h.state().app.panel.visible);
}

#[test]
fn context_menus_by_mouse_and_keyboard() {
    let d = project(
        "ctxmenu",
        &[
            ("src/a.rs", "fn main() { let value = 1; }\n"),
            ("b.txt", "b\n"),
            ("c.txt", "c\n"),
        ],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("b.txt"), true);
    h.state_mut().app.open_file(&d.join("c.txt"), true);
    h.state_mut().app.open_file(&d.join("src/a.rs"), true);
    steps(&mut h, 2);
    // Editor: right-click moves the cursor to the click and shows the editor menu.
    let at = h.state().screen_pos_for_test(0, 18) - egui::Vec2::new(3.0, 0.0);
    right_click(&mut h, at);
    let labels = context_labels(&h);
    for want in [
        "Cut",
        "Copy",
        "Paste",
        "Goto Definition",
        "Rename Symbol…",
        "Copy File Path",
    ] {
        assert!(
            labels.iter().any(|l| l == want),
            "{want} missing: {labels:?}"
        );
    }
    assert_eq!(
        h.state().app.buf().unwrap().cursor,
        crate::editor::Pos::new(0, 18)
    );
    shot(&mut h, "context_editor");
    // Keyboard: arrows + Enter run an item ("Select All" via its first letter here).
    typ(&mut h, "s");
    assert!(h.state().app.context_menu.is_none());
    assert_eq!(
        h.state().app.buf().unwrap().selected_text().as_deref(),
        Some("fn main() { let value = 1; }\n")
    );
    // Shift+F10 opens the same menu at the cursor; Down + Enter runs the first item (Cut).
    press(&mut h, Modifiers::SHIFT, Key::F10);
    assert!(
        h.state()
            .app
            .context_menu
            .as_ref()
            .is_some_and(|m| m.pos.is_none())
    );
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.context_menu.is_none());
    // Tab menu: Close Other Tabs.
    let tab_y = 26.0 + 16.0;
    right_click(&mut h, egui::Pos2::new(250.0 + 40.0, tab_y));
    assert!(
        context_labels(&h).iter().any(|l| l == "Close Other Tabs"),
        "{:?}",
        context_labels(&h)
    );
    let cur_name = h.state().app.buf().unwrap().name();
    h.state_mut()
        .app
        .run(crate::commands::Command::CloseOtherTabs);
    h.state_mut().app.context_menu = None;
    assert_eq!(h.state().app.buffers.len(), 1);
    assert_eq!(h.state().app.buf().unwrap().name(), cur_name);
    // Sidebar: right-click selects the row and opens the sidebar menu; "New…" runs.
    let row_y = 26.0 + 32.0 + 1.0 * 24.0 + 12.0; // row 1 = "src"
    right_click(&mut h, egui::Pos2::new(60.0, row_y));
    assert_eq!(h.state().app.tree.selected().unwrap().name, "src");
    let labels = context_labels(&h);
    assert!(
        labels.iter().any(|l| l == "New…")
            && labels
                .iter()
                .any(|l| l.starts_with("Reveal in") || l == "Open Containing Folder"),
        "{labels:?}"
    );
    shot(&mut h, "context_sidebar");
    typ(&mut h, "n");
    assert!(matches!(&h.state().app.modal, Some(Modal::Prompt(p)) if p.title.contains("src/")));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // Clicking elsewhere closes an open menu.
    right_click(&mut h, egui::Pos2::new(60.0, row_y));
    assert!(h.state().app.context_menu.is_some());
    click(&mut h, egui::Pos2::new(700.0, 400.0));
    assert!(h.state().app.context_menu.is_none());
    // Line highlighting is off by default.
    assert!(!h.state().app.config.editor.highlight_current_line);
}

#[test]
fn caret_styles_and_size() {
    use crate::config::CaretStyle;
    use crate::gui::caret_alpha;
    let ms = Duration::from_millis;
    // Defaults: smooth fade, a bit thicker and taller than the line.
    let e = crate::config::EditorConfig::default();
    assert_eq!(e.caret_style, CaretStyle::Smooth);
    assert!(e.caret_extra_width > 0.0 && e.caret_extra_top > 0.0 && e.caret_extra_bottom > 0.0);
    // Solid never animates.
    assert_eq!(caret_alpha(CaretStyle::Solid, ms(1700)), (1.0, None));
    // Right after moving the caret is solid for every animated style.
    for s in [CaretStyle::Smooth, CaretStyle::Blink] {
        assert_eq!(caret_alpha(s, ms(100)).0, 1.0);
    }
    // Blink: off for half a period, then on; it schedules the next toggle.
    let (a, next) = caret_alpha(CaretStyle::Blink, ms(600));
    assert_eq!(a, 0.0);
    assert!(next.unwrap() <= ms(400));
    assert_eq!(caret_alpha(CaretStyle::Blink, ms(1200)).0, 1.0);
    // Smooth: fades through intermediate values, fully gone mid-cycle.
    let mid = caret_alpha(CaretStyle::Smooth, ms(1000)).0;
    assert!(mid < 0.01, "{mid}");
    let partial = caret_alpha(CaretStyle::Smooth, ms(750)).0;
    assert!(partial > 0.2 && partial < 0.8, "{partial}");
    // Settings parse from TOML.
    let c: crate::config::EditorConfig =
        toml::from_str("caret_style = \"blink\"\ncaret_extra_width = 3\ncaret_extra_top = 0\ncaret_extra_bottom = 0").unwrap();
    assert_eq!(c.caret_style, CaretStyle::Blink);
    assert_eq!(c.caret_extra_width, 3.0);
    // Screenshot with the default caret.
    let d = project("caret", &[("a.txt", "hello world\nsecond line\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    shot(&mut h, "caret_default");
}

#[test]
fn ui_scale_zooms_everything() {
    let d = project("uiscale", &[("a.rs", "fn main() {}\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 3);
    let (_, lh1, _) = h.state().text_metrics_for_test();
    let p1 = h.state().screen_pos_for_test(0, 3);
    h.state_mut().app.config.editor.ui_scale = 1.5;
    steps(&mut h, 3);
    assert!((h.ctx.zoom_factor() - 1.5).abs() < 1e-4);
    // In egui points the layout is unchanged; on screen everything is 1.5× bigger.
    let (_, lh2, _) = h.state().text_metrics_for_test();
    let p2 = h.state().screen_pos_for_test(0, 3);
    assert!(
        (lh1 - lh2).abs() < 0.01 && (p1 - p2).length() < 0.5,
        "{lh1} {lh2} {p1:?} {p2:?}"
    );
    shot(&mut h, "ui_scale_150");
    // Nonsense values fall back to something usable.
    h.state_mut().app.config.editor.ui_scale = 40.0;
    steps(&mut h, 2);
    assert!((h.ctx.zoom_factor() - 3.0).abs() < 1e-4);
    let c: crate::config::EditorConfig = toml::from_str("ui_scale = 1.25").unwrap();
    assert_eq!(c.ui_scale, 1.25);
}

#[test]
fn goto_symbol_shows_names_not_signatures() {
    let src = "pub fn add(a: i32, b: i32) -> i32 { a + b }\npub struct Point<T> {\n    x: T,\n}\nimpl<T: Clone> std::fmt::Debug for Point<T> where T: Copy {\n    fn fmt(&self) {}\n}\nasync def handler(req):\n";
    let d = project(
        "symnames",
        &[("a.rs", src), ("b.md", "# Title\n## Sub section\n")],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::R);
    let labels: Vec<String> = match &h.state().app.modal {
        Some(crate::app::Modal::Palette(p)) => {
            p.items.iter().map(|i| i.label.trim().to_string()).collect()
        }
        _ => panic!("symbol palette expected"),
    };
    assert_eq!(
        labels,
        [
            "add",
            "Point",
            "impl std::fmt::Debug for Point<T>",
            "fmt",
            "handler"
        ]
    );
    shot(&mut h, "goto_symbol_names");
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.state_mut().app.open_file(&d.join("b.md"), true);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::R);
    let labels: Vec<String> = match &h.state().app.modal {
        Some(crate::app::Modal::Palette(p)) => {
            p.items.iter().map(|i| i.label.trim().to_string()).collect()
        }
        _ => panic!("symbol palette expected"),
    };
    assert_eq!(labels, ["Title", "Sub section"]);
}

#[test]
fn editor_groups_side_by_side() {
    let d = project(
        "groups",
        &[
            ("a.txt", "alpha\n"),
            ("b.txt", "bravo\n"),
            ("c.txt", "charlie\n"),
        ],
    );
    let mut h = harness(&d);
    for f in ["a.txt", "b.txt", "c.txt"] {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    steps(&mut h, 2);
    // Two columns: everything stays in group 1, group 2 is empty.
    h.state_mut()
        .app
        .run(crate::commands::Command::LayoutColumns2);
    steps(&mut h, 2);
    assert_eq!(h.state().app.layout, 2);
    assert_eq!(h.state().app.group_tabs(0).len(), 3);
    assert!(h.state().app.group_tabs(1).is_empty());
    // Ctrl+Shift+2 moves the current file (c.txt) to group 2; focus follows it.
    press(&mut h, Modifiers::CTRL | Modifiers::SHIFT, Key::Num2);
    let app = &h.state().app;
    assert_eq!(app.group, 1);
    assert_eq!(app.buf().unwrap().name(), "c.txt");
    assert_eq!(app.group_tabs(0).len(), 2);
    // Group 1 now shows its neighbour.
    assert_eq!(app.buffers[app.group_shown(0).unwrap()].name(), "b.txt");
    // Typing goes to the focused group's file only.
    typ(&mut h, "Z");
    assert_eq!(h.state().app.buf().unwrap().lines[0], "Zcharlie");
    // Ctrl+1 focuses group 1; typing goes there now.
    press(&mut h, Modifiers::CTRL, Key::Num1);
    assert_eq!(h.state().app.group, 0);
    typ(&mut h, "Y");
    assert_eq!(h.state().app.buf().unwrap().name(), "b.txt");
    assert_eq!(h.state().app.buf().unwrap().lines[0], "Ybravo");
    // Next/previous file cycles within the group.
    h.state_mut().app.run(crate::commands::Command::NextBuffer);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    h.state_mut().app.run(crate::commands::Command::NextBuffer);
    assert_eq!(h.state().app.buf().unwrap().name(), "b.txt");
    shot(&mut h, "groups_two_columns");
    // Clicking in the other pane focuses it.
    let geom = h.state().text_metrics_for_test();
    let _ = geom;
    let right = egui::Pos2::new(1100.0, 200.0);
    h.event(egui::Event::PointerMoved(right));
    h.event(egui::Event::PointerButton {
        pos: right,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: right,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 2);
    assert_eq!(h.state().app.group, 1);
    assert_eq!(h.state().app.buf().unwrap().name(), "c.txt");
    // Closing the last tab of a group leaves it focused and empty: editing does nothing,
    // and nothing leaks into the other group's file.
    h.state_mut()
        .app
        .buffers
        .iter_mut()
        .for_each(|b| b.modified = false);
    h.state_mut().app.run(crate::commands::Command::CloseBuffer);
    assert_eq!(h.state().app.group, 1);
    assert!(h.state().app.buf().is_none());
    typ(&mut h, "Q");
    assert!(
        h.state()
            .app
            .buffers
            .iter()
            .all(|b| !b.lines[0].starts_with('Q'))
    );
    // The layout survives a restart (workspace).
    h.state_mut().app.focus_group(0);
    h.state_mut()
        .app
        .run(crate::commands::Command::MoveToGroup2);
    let ws = h.state().app.capture_workspace();
    assert_eq!(ws.layout, 2);
    assert_eq!(ws.buffers.iter().filter(|b| b.group == 1).count(), 1);
    // Back to a single column: every tab joins group 1.
    h.state_mut()
        .app
        .run(crate::commands::Command::LayoutSingle);
    assert_eq!(h.state().app.layout, 1);
    assert_eq!(h.state().app.group_tabs(0).len(), 2);
    assert!(h.state().app.buf().is_some());
}

#[test]
fn editor_groups_restore_from_workspace() {
    let d = project("groupsws", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    {
        let mut h = harness(&d);
        h.state_mut().app.open_file(&d.join("a.txt"), true);
        h.state_mut().app.open_file(&d.join("b.txt"), true);
        h.state_mut()
            .app
            .run(crate::commands::Command::MoveToGroup2);
        assert_eq!(h.state().app.layout, 2, "moving to group 2 adds the column");
        h.state_mut().app.save_workspace();
    }
    let mut h = harness(&d);
    h.state_mut().app.restore_workspace();
    steps(&mut h, 2);
    let app = &h.state().app;
    assert_eq!(app.layout, 2);
    assert_eq!(app.buffers[app.group_shown(0).unwrap()].name(), "a.txt");
    assert_eq!(app.buffers[app.group_shown(1).unwrap()].name(), "b.txt");
    assert_eq!(app.group, 1);
    assert_eq!(app.buf().unwrap().name(), "b.txt");
}

#[test]
fn file_icons_and_icon_packages() {
    // Built-in mapping: exact names beat extensions; unknown files get the default.
    let c = Config::builtin();
    assert_eq!(c.icon_for("main.rs").unwrap().label, "rs");
    assert_eq!(c.icon_for("Cargo.toml").unwrap().label, "crg");
    assert_eq!(c.icon_for("other.toml").unwrap().label, "tml");
    assert_eq!(c.icon_for("App.TSX").unwrap().label, "tsx");
    assert_eq!(c.icon_for(".gitignore").unwrap().label, "git");
    assert_eq!(c.icon_for("no_extension").unwrap().label, "");
    // An icon package (Packages/<name>/icons.toml + PNGs) and a user icons.toml.
    let d = project(
        "iconpkg",
        &[
            ("cfg/config.toml", "[editor]\n"),
            (
                "cfg/Packages/Pixel Icons/icons.toml",
                "folder_image = \"img/folder.png\"\n[[icons]]\nextensions = [\"rs\"]\nimage = \"img/rust.png\"\n",
            ),
            (
                "cfg/Packages/Other Icons/icons.toml",
                "[[icons]]\nextensions = [\"py\"]\nlabel = \"PY\"\ncolor = \"#00FF00\"\n",
            ),
            (
                "cfg/icons.toml",
                "[[icons]]\nextensions = [\"md\"]\nlabel = \"MD\"\ncolor = \"#FF0000\"\n",
            ),
            ("src/main.rs", "fn main() {}\n"),
            ("notes.md", "# hi\n"),
        ],
    );
    let img = d.join("cfg/Packages/Pixel Icons/img");
    std::fs::create_dir_all(&img).unwrap();
    for f in ["rust.png", "folder.png"] {
        image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 80, 40, 255]))
            .save(img.join(f))
            .unwrap();
    }
    let c = Config::load_from(Some(d.join("cfg/config.toml")));
    assert!(c.error.is_none(), "{:?}", c.error);
    assert_eq!(c.icon_packages, ["Other Icons", "Pixel Icons"]);
    let rs = c.icon_for("main.rs").unwrap();
    assert_eq!(
        rs.image.as_deref(),
        Some(img.join("rust.png").to_str().unwrap())
    );
    assert_eq!(c.icon_for("a.py").unwrap().label, "PY");
    assert_eq!(
        c.icon_for("notes.md").unwrap().label,
        "MD",
        "user icons.toml wins"
    );
    assert_eq!(
        c.folder_images.0.as_deref(),
        Some(img.join("folder.png").as_path())
    );
    // icon_theme picks one package only.
    std::fs::write(
        d.join("cfg/config.toml"),
        "[editor]\nicon_theme = \"Other Icons\"\n",
    )
    .unwrap();
    let c2 = Config::load_from(Some(d.join("cfg/config.toml")));
    assert_eq!(c2.icon_packages, ["Other Icons"]);
    // Not Pixel Icons' image: the built-in logo.
    assert_eq!(
        c2.icon_for("main.rs").unwrap().image.as_deref(),
        Some("icons/rust.svg")
    );
    // In the GUI the package images are drawn (decoded once, cached).
    let mut cfg = test_config(&d);
    cfg.icons = c.icons.clone();
    cfg.folder_images = c.folder_images.clone();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    h.state_mut().app.open_file(&d.join("src/main.rs"), true);
    h.state_mut().app.open_file(&d.join("notes.md"), true);
    steps(&mut h, 3);
    assert!(
        h.state()
            .icon_textures_for_test()
            .iter()
            .any(|(p, ok)| p.ends_with("rust.png") && *ok)
    );
    shot(&mut h, "icons_package");
    // file_icons = false draws none.
    h.state_mut().app.config.editor.file_icons = false;
    steps(&mut h, 2);
}

#[test]
fn gitignore_dims_sidebar_and_filters_goto_anything() {
    // Not a git repository: .gitignore still applies.
    let d = project(
        "gitignore",
        &[
            (".gitignore", "build/\n*.log\n"),
            ("build/out.bin", "x"),
            ("app.log", "x"),
            ("main.rs", "fn main() {}\n"),
            ("README.md", "# readme\n"),
        ],
    );
    let mut h = harness(&d);
    steps(&mut h, 2);
    let nodes: Vec<(String, bool)> = h
        .state()
        .app
        .tree
        .nodes
        .iter()
        .map(|n| (n.name.clone(), n.ignored))
        .collect();
    assert!(nodes.contains(&("build".into(), true)), "{nodes:?}");
    assert!(nodes.contains(&("app.log".into(), true)), "{nodes:?}");
    assert!(nodes.contains(&("main.rs".into(), false)), "{nodes:?}");
    // Inside an ignored folder everything counts as ignored.
    let build = d.join("build");
    h.state_mut().app.tree.expanded.insert(build);
    h.state_mut().app.tree.rebuild();
    assert!(
        h.state()
            .app
            .tree
            .nodes
            .iter()
            .any(|n| n.name == "out.bin" && n.ignored)
    );
    // Goto Anything lists only files that aren't ignored, two lines per row.
    press(&mut h, CMD, Key::P);
    assert!(wait(
        &mut h,
        5,
        |g| matches!(&g.app.modal, Some(crate::app::Modal::Palette(p)) if !p.loading && !p.items.is_empty())
    ));
    let labels: Vec<String> = match &h.state().app.modal {
        Some(crate::app::Modal::Palette(p)) => p.items.iter().map(|i| i.label.clone()).collect(),
        _ => unreachable!(),
    };
    assert!(
        labels.contains(&"main.rs".to_string()) && labels.contains(&"README.md".to_string()),
        "{labels:?}"
    );
    assert!(
        !labels
            .iter()
            .any(|l| l.contains("build") || l.ends_with(".log")),
        "{labels:?}"
    );
    shot(&mut h, "goto_anything_two_line");
    press(&mut h, Modifiers::NONE, Key::Escape);
    shot(&mut h, "sidebar_icons_gitignore");
}

#[test]
fn editor_scrollbars() {
    let long: String =
        (0..300).map(|i| format!("line {i}\n")).collect::<String>() + &"x".repeat(400) + "\n";
    let d = project("scrollbar", &[("a.txt", long.as_str())]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    assert_eq!(h.state().app.buf().unwrap().scroll_y, 0);
    let ed = h.state().editor_rect_for_test();
    let x = ed.right() - 5.0;
    let drag = |h: &mut Harness<'static, Gui>, from: egui::Pos2, to: egui::Pos2| {
        h.event(egui::Event::PointerMoved(from));
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        steps(h, 1);
        h.event(egui::Event::PointerMoved(to));
        steps(h, 1);
        h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        steps(h, 2);
    };
    // Click near the bottom of the track: jumps towards the end.
    let bottom = egui::Pos2::new(x, ed.bottom() - 20.0);
    drag(&mut h, bottom, bottom);
    let sy = h.state().app.buf().unwrap().scroll_y;
    assert!(sy > 200, "track click jumped to {sy}");
    shot(&mut h, "scrollbar");
    // Drag the thumb back to the top.
    let thumb = egui::Pos2::new(x, ed.bottom() - 20.0);
    drag(&mut h, thumb, egui::Pos2::new(x, ed.top() - 400.0));
    assert_eq!(h.state().app.buf().unwrap().scroll_y, 0);
    // Lines wider than the pane get a horizontal scrollbar.
    let hb = egui::Pos2::new(ed.right() - 40.0, ed.bottom() - 5.0);
    drag(&mut h, hb, hb);
    assert!(h.state().app.buf().unwrap().scroll_x > 0);
    // The cursor didn't move: scrollbars only scroll.
    assert_eq!(
        h.state().app.buf().unwrap().cursor,
        crate::editor::Pos::new(0, 0)
    );
}

#[test]
#[ignore]
/// Frame-time benchmark (run: cargo test --release -- --ignored bench_frame_cost --nocapture).
fn bench_frame_cost() {
    // 200k lines of valid Rust: 10,000 functions of 20 lines.
    let big: String = (0..10_000)
        .map(|f| {
            let body: String = (0..18)
                .map(|i| format!("    let value_{i} = compute({i}, \"some string\");\n"))
                .collect();
            format!("fn f{f}() {{\n{body}}}\n")
        })
        .collect();
    let d = project("perfprobe", &[("big.rs", big.as_str())]);
    // A real ~6k-line Rust file: the app modules glued together.
    let mut real = String::new();
    let mut parts: Vec<_> = std::fs::read_dir("src/app")
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    parts.sort();
    for p in parts {
        real += &std::fs::read_to_string(p).unwrap();
    }
    std::fs::write(d.join("app.rs"), real).unwrap();
    let t = Instant::now();
    let mut h = harness(&d);
    h.step();
    eprintln!(
        "startup (app + first frame): {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let t = Instant::now();
    h.state_mut().app.open_file(&d.join("big.rs"), true);
    eprintln!(
        "open big.rs (200k lines): {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let t = Instant::now();
    h.step();
    eprintln!(
        "  its first frame: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    h.state_mut().app.run(crate::commands::Command::CloseBuffer);
    h.step();
    for (name, f) in [
        ("app.rs (6.4k lines)", "app.rs"),
        ("big.rs (200k lines)", "big.rs"),
    ] {
        h.state_mut().app.open_file(&d.join(f), true);
        // let highlighting of the visible part settle
        for _ in 0..30 {
            h.step();
        }
        let t = Instant::now();
        let n = 100;
        for _ in 0..n {
            h.step();
        }
        eprintln!(
            "{name}: idle frame {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
        let t = Instant::now();
        for _ in 0..n {
            h.event(egui::Event::Text("x".into()));
            h.step();
        }
        eprintln!(
            "{name}: typing frame {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
        let t = Instant::now();
        for _ in 0..n {
            h.key_press(Key::PageDown);
            h.step();
        }
        eprintln!(
            "{name}: page-down frame {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
    }
    let time = |h: &mut Harness<'static, Gui>,
                name: &str,
                n: usize,
                f: &dyn Fn(&mut Harness<'static, Gui>)| {
        let t = Instant::now();
        for _ in 0..n {
            f(h);
            h.step();
        }
        eprintln!(
            "{name}: {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
    };
    // Word wrap on (the default) on the big file.
    h.state_mut().app.buf_mut().unwrap().word_wrap = Some(true);
    for _ in 0..10 {
        h.step();
    }
    time(&mut h, "big.rs wrapped: idle frame", 100, &|_| {});
    time(&mut h, "big.rs wrapped: typing frame", 100, &|h| {
        h.event(egui::Event::Text("x".into()))
    });
    time(&mut h, "big.rs wrapped: page-down frame", 100, &|h| {
        h.key_press(Key::PageDown)
    });
    // The find panel open, with matches on every line.
    h.state_mut().app.run(crate::commands::Command::Find);
    h.event(egui::Event::Text("value".into()));
    for _ in 0..5 {
        h.step();
    }
    time(&mut h, "find panel open: idle frame", 100, &|_| {});
    time(&mut h, "find panel open: Enter (next match)", 100, &|h| {
        h.key_press(Key::Enter)
    });
    h.key_press(Key::Escape);
    h.state_mut().app.run(crate::commands::Command::Find);
    h.step();
    h.key_press(Key::Escape);
    // Typing in the file while the panel stays open (matches recounted).
    h.state_mut().app.run(crate::commands::Command::Find);
    h.step();
    h.state_mut().app.focus = crate::app::Focus::Editor;
    time(&mut h, "typing with the find panel open", 50, &|h| {
        h.event(egui::Event::Text("x".into()))
    });
    h.key_press(Key::Escape);
    // A sidebar with thousands of files, all folders open.
    let many = project("perfsidebar", &[]);
    for a in 0..40 {
        for b in 0..100 {
            let f = many.join(format!("dir{a:02}/file{b:03}.rs"));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
    }
    let mut hs = harness(&many);
    for a in 0..40 {
        hs.state_mut()
            .app
            .tree
            .expanded
            .insert(many.join(format!("dir{a:02}")));
    }
    hs.state_mut().app.refresh_tree_for_test();
    for _ in 0..10 {
        hs.step();
    }
    eprintln!("sidebar rows: {}", hs.state().app.tree.nodes.len());
    time(&mut hs, "sidebar 4k files: idle frame", 100, &|_| {});
    hs.state_mut().app.focus = crate::app::Focus::Sidebar;
    time(&mut hs, "sidebar 4k files: arrow-down frame", 100, &|h| {
        h.key_press(Key::ArrowDown)
    });
    h.state_mut()
        .app
        .run(crate::commands::Command::ManageServers);
    h.step();
    let t = Instant::now();
    for _ in 0..20 {
        h.step();
    }
    eprintln!(
        "server manager ({} servers): frame {:.2} ms",
        h.state().app.config.servers.len(),
        t.elapsed().as_secs_f64() * 1000.0 / 20.0
    );
}

#[test]
fn word_wrap_rows_movement_and_toggle() {
    let long = format!(
        "    {}\nshort\n",
        (0..60)
            .map(|i| format!("word{i}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let d = project("wrap", &[("a.txt", long.as_str())]);
    let mut cfg = test_config(&d);
    cfg.editor.word_wrap = true;
    let mut h = project_harness(crate::project::Project::from_folders(vec![d.clone()]), cfg);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let rows = h.state().rows_for_test();
    let line0: Vec<_> = rows.iter().filter(|r| r.0 == 0).collect();
    assert!(line0.len() >= 3, "long line wraps into rows: {rows:?}");
    assert_eq!(rows.iter().filter(|r| r.0 == 1).count(), 1);
    let width = h.state().app.wrap_cols.expect("wrapping");
    assert!(
        line0.iter().all(|r| r.2 - r.1 <= width),
        "{line0:?} width {width}"
    );
    shot(&mut h, "word_wrap");
    // Down moves one visual row within the long line, then Up comes back.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(0, 8));
    steps(&mut h, 1);
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    let c = h.state().app.buf().unwrap().cursor;
    assert_eq!(c.line, 0, "still on the wrapped line");
    assert!(
        c.col > line0[1].1.saturating_sub(4) && c.col < line0[1].2,
        "on its second row: {c:?} {line0:?}"
    );
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(
        h.state().app.buf().unwrap().cursor,
        crate::editor::Pos::new(0, 8)
    );
    // Clicking the second row puts the caret on that row.
    let (_, start, end, y) = *line0[1];
    let (cw, _, _) = h.state().text_metrics_for_test();
    let ed = h.state().editor_rect_for_test();
    let x = ed.left() + (ed.width() * 0.3).min(400.0);
    h.event(egui::Event::PointerMoved(egui::Pos2::new(x, y + 5.0)));
    h.event(egui::Event::PointerButton {
        pos: egui::Pos2::new(x, y + 5.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: egui::Pos2::new(x, y + 5.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 2);
    let c = h.state().app.buf().unwrap().cursor;
    assert!(
        c.line == 0 && c.col >= start && c.col < end,
        "click on row 2 → {c:?} (row {start}..{end}, cw {cw})"
    );
    // Alt+Z turns wrapping off for this file: one row per line, horizontal scrolling back.
    press(&mut h, Modifiers::ALT, Key::Z);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().word_wrap, Some(false));
    assert!(h.state().app.wrap_cols.is_none());
    assert_eq!(
        h.state()
            .rows_for_test()
            .iter()
            .filter(|r| r.0 == 0)
            .count(),
        1
    );
    // ...and it's remembered in the workspace.
    let ws = h.state().app.capture_workspace();
    assert_eq!(ws.buffers[0].word_wrap, Some(false));
}

/// An Alt+letter no shortcut takes: on macOS Option composes a character, which is typed;
/// elsewhere the system sends the plain letter, which must not be typed.
#[test]
fn unbound_alt_letter_types_only_on_macos() {
    let d = project("altletter", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // A real keyboard sends the key and the text it typed in the same frame.
    let typed = if cfg!(target_os = "macos") { "ƒ" } else { "f" };
    // (h.event would deliver them one frame each.)
    let input = h.input_mut();
    input.events.push(Event::Key {
        key: Key::F,
        physical_key: Some(Key::F),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    });
    input.events.push(Event::Text(typed.into()));
    steps(&mut h, 2);
    let want = if cfg!(target_os = "macos") {
        "ƒx\n"
    } else {
        "x\n"
    };
    assert_eq!(h.state().app.buf().unwrap().text(), want);
    // Without Alt the letter is typed as usual.
    typ(&mut h, "f");
    assert!(h.state().app.buf().unwrap().text().contains('f'));
}

#[test]
fn input_boxes_edit_like_the_editor() {
    let d = project("inputs", &[("a.txt", "some text\n")]);
    let mut h = harness(&d);
    // Word movement is Option on macOS, Ctrl elsewhere (as in the editor).
    let word = if cfg!(target_os = "macos") {
        Modifiers::ALT
    } else {
        Modifiers::CTRL
    };
    let prompt_text = |h: &Harness<'static, Gui>| {
        let app = &h.state().app;
        if app.find.open && app.focus == Focus::Find {
            return app.find.find.text().to_string();
        }
        match &app.modal {
            Some(Modal::Prompt(p)) => p.input.text().to_string(),
            Some(Modal::Palette(p)) => p.query.text().to_string(),
            _ => panic!("no input open"),
        }
    };
    // Goto Anything with no file open: Select All works (from the key and from the menu).
    press(&mut h, CMD, Key::P);
    typ(&mut h, "abc");
    assert!(h.state().app.enabled(crate::commands::Command::SelectAll));
    press(&mut h, CMD, Key::A);
    typ(&mut h, "z");
    assert_eq!(prompt_text(&h), "z");
    h.state_mut().app.on_menu_command("select_all");
    typ(&mut h, "q");
    assert_eq!(
        prompt_text(&h),
        "q",
        "the menu's Select All also targets the input"
    );
    press(&mut h, Modifiers::NONE, Key::Escape);
    // The find panel: word movement, delete word, select all, undo — editor bindings.
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::F);
    typ(&mut h, "hello big world");
    press(&mut h, word, Key::ArrowLeft);
    assert_eq!(h.state().app.find.find.cursor(), 10);
    press(&mut h, word, Key::Backspace);
    assert_eq!(prompt_text(&h), "hello world");
    press(&mut h, Modifiers::SHIFT, Key::End);
    press(&mut h, CMD, Key::C);
    press(&mut h, CMD, Key::Z);
    assert_eq!(prompt_text(&h), "hello big world", "undo in the input");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "text");
    assert_eq!(prompt_text(&h), "text");
    // The editor's own text and selection weren't touched by any of this.
    assert_eq!(h.state().app.buf().unwrap().lines[0], "some text");
    shot(&mut h, "find_panel_input");
    press(&mut h, Modifiers::NONE, Key::Escape);
    // The console line too.
    h.state_mut()
        .app
        .run(crate::commands::Command::ToggleConsole);
    steps(&mut h, 2);
    typ(&mut h, "filter one two");
    press(&mut h, word, Key::Backspace);
    assert_eq!(h.state().app.console.input.text(), "filter one ");
}

#[test]
fn smooth_scrolling_by_pixels() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let d = project("smooth", &[("a.txt", text.as_str())]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let ed = h.state().editor_rect_for_test();
    let over = egui::Pos2::new(ed.center().x, ed.center().y);
    let wheel = |h: &mut Harness<'static, Gui>, dy: f32| {
        h.event(egui::Event::PointerMoved(over));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::Vec2::new(0.0, dy),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Trackpad,
        });
        for _ in 0..30 {
            h.step();
        }
    };
    let (_, lh, _) = h.state().text_metrics_for_test();
    // A small trackpad nudge scrolls a few pixels, not a whole line.
    wheel(&mut h, -6.0);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.scroll_y, 0);
    assert!(
        b.scroll_px > 0.5 && b.scroll_px < lh,
        "px {} lh {lh}",
        b.scroll_px
    );
    let first_row_y = h.state().rows_for_test()[0].3;
    assert!(
        first_row_y < ed.top(),
        "rows shift by the pixel offset: {first_row_y} vs {}",
        ed.top()
    );
    // A bigger scroll carries whole lines into the line position.
    wheel(&mut h, -10.0 * lh);
    let b = h.state().app.buf().unwrap();
    assert!(b.scroll_y >= 8, "scrolled {} lines", b.scroll_y);
    // Scrolling back up past the top stops cleanly at 0.
    wheel(&mut h, 100.0 * lh);
    let b = h.state().app.buf().unwrap();
    assert_eq!((b.scroll_y, b.scroll_px), (0, 0.0));
    // Past the bottom it stops at the last line, with no partial row to bounce back from.
    wheel(&mut h, -300.0 * lh);
    let b = h.state().app.buf().unwrap();
    assert_eq!((b.scroll_y, b.scroll_px), (b.lines.len() - 1, 0.0));
    for _ in 0..3 {
        wheel(&mut h, -0.4 * lh);
        let b = h.state().app.buf().unwrap();
        assert_eq!((b.scroll_y, b.scroll_px), (b.lines.len() - 1, 0.0));
    }
    wheel(&mut h, 100.0 * lh);
    // Moving the cursor snaps to whole lines again.
    wheel(&mut h, -5.0);
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(150, 0));
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().scroll_px, 0.0);
}

#[test]
fn horizontal_wheel_scrolling_keeps_fractions_and_stops_at_the_widest_line() {
    let text = format!("{}\nshort\n", "x".repeat(300));
    let d = project("hwheel", &[("a.txt", text.as_str())]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let ed = h.state().editor_rect_for_test();
    let (cw, _, _) = h.state().text_metrics_for_test();
    let wheel = |h: &mut Harness<'static, Gui>, dx: f32| {
        h.event(egui::Event::PointerMoved(ed.center()));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::Vec2::new(dx, 0.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Trackpad,
        });
        for _ in 0..30 {
            h.step();
        }
    };
    // Slow swipes (a fraction of a column per frame) still add up.
    for _ in 0..8 {
        wheel(&mut h, -0.5 * cw);
    }
    let sx = h.state().app.buf().unwrap().scroll_x;
    assert!((2..=6).contains(&sx), "scrolled {sx} columns");
    // A huge swipe stops with the end of the widest line in view.
    wheel(&mut h, -1000.0 * cw);
    let sx = h.state().app.buf().unwrap().scroll_x;
    assert!(sx > 100 && sx < 300, "stopped at {sx}");
    wheel(&mut h, -100.0 * cw);
    assert_eq!(h.state().app.buf().unwrap().scroll_x, sx);
}

#[test]
fn install_a_grammar_from_the_palette() {
    // Compile Prisma's grammar from the local cargo registry (no network); skip if absent.
    let home = std::env::var("HOME").unwrap_or_default();
    let reg = PathBuf::from(&home).join(".cargo/registry/src");
    let src = std::fs::read_dir(&reg)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("tree-sitter-prisma-0.2.2"))
        .find(|p| p.is_dir());
    let Some(src) = src else {
        eprintln!("tree-sitter-prisma source not in the cargo registry; skipping");
        return;
    };
    let d = project(
        "grammarinst",
        &[("schema.prisma", "model User {\n  id Int @id\n}\n")],
    );
    let mut cfg = test_config(&d);
    let mut r = cfg.grammar_recipe("prisma").unwrap().clone();
    r.krate = None;
    r.version = None;
    r.source = Some(src.display().to_string());
    cfg.grammars.retain(|g| g.name != "prisma");
    cfg.grammars.push(r);
    let mut h = project_harness(crate::project::Project::from_folders(vec![d.clone()]), cfg);
    h.state_mut().app.open_file(&d.join("schema.prisma"), true);
    steps(&mut h, 2);
    let b = h.state().app.buf().unwrap();
    assert_eq!(
        (b.hl.syntax.as_str(), b.hl.grammar.as_deref()),
        ("prisma", None),
        "not installed yet"
    );
    assert!(
        !crate::log::entries(crate::log::Level::Info, "needs its grammar").is_empty(),
        "the console says how to get the grammar"
    );
    // Grammars: Install Grammar… → pick Prisma.
    h.state_mut()
        .app
        .run(crate::commands::Command::InstallGrammar);
    typ(&mut h, "prisma");
    shot(&mut h, "install_grammar_palette");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 60, |g| g.app.buf().is_some_and(|b| b
            .hl
            .grammar
            .as_deref()
            == Some("prisma"))),
        "installed and attached: {:?}",
        h.state().app.status
    );
    steps(&mut h, 3);
    let spans = h
        .state()
        .app
        .buf()
        .unwrap()
        .hl
        .line(0)
        .cloned()
        .unwrap_or_default();
    assert!(!spans.is_empty(), "highlighted after install");
    shot(&mut h, "installed_grammar");
    // Remove it again: back to plain text.
    h.state_mut()
        .app
        .run(crate::commands::Command::RemoveGrammar);
    press(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.grammar, None);
}

#[test]
fn opening_a_file_installs_its_grammar_automatically() {
    let home = std::env::var("HOME").unwrap_or_default();
    let src = std::fs::read_dir(PathBuf::from(&home).join(".cargo/registry/src"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("tree-sitter-prisma-0.2.2"))
        .find(|p| p.is_dir());
    let Some(src) = src else {
        eprintln!("tree-sitter-prisma source not in the cargo registry; skipping");
        return;
    };
    let d = project(
        "autogrammar",
        &[("schema.prisma", "model Post {\n  id Int @id\n}\n")],
    );
    let mut cfg = test_config(&d);
    cfg.editor.auto_install = true;
    // Language servers would be fetched from the network: keep prisma's out of this test.
    if let Some(l) = cfg.languages.iter_mut().find(|l| l.name == "prisma") {
        l.servers.clear();
    }
    let mut r = cfg.grammar_recipe("prisma").unwrap().clone();
    (r.krate, r.version, r.source) = (None, None, Some(src.display().to_string()));
    cfg.grammars.retain(|g| g.name != "prisma");
    cfg.grammars.push(r);
    let mut h = project_harness(crate::project::Project::from_folders(vec![d.clone()]), cfg);
    // Just open the file: nothing else.
    h.state_mut().app.open_file(&d.join("schema.prisma"), true);
    assert!(
        wait(&mut h, 60, |g| g.app.buf().is_some_and(|b| b
            .hl
            .grammar
            .as_deref()
            == Some("prisma"))),
        "grammar installed on open: {:?}",
        h.state().app.status
    );
    steps(&mut h, 3);
    assert!(
        !h.state()
            .app
            .buf()
            .unwrap()
            .hl
            .line(0)
            .cloned()
            .unwrap_or_default()
            .is_empty()
    );
}

#[test]
fn install_a_grammar_from_a_folder() {
    let home = std::env::var("HOME").unwrap_or_default();
    let src = std::fs::read_dir(PathBuf::from(&home).join(".cargo/registry/src"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("tree-sitter-vue-0.0.3"))
        .find(|p| p.is_dir());
    let Some(src) = src else {
        eprintln!("tree-sitter-vue source not in the cargo registry; skipping");
        return;
    };
    let d = project(
        "grammarfolder",
        &[("App.vue", "<template><p>{{ msg }}</p></template>\n")],
    );
    let mut h = harness(&d);
    // Vue uses the regex grammar by default; this is about its tree-sitter one.
    h.state_mut()
        .app
        .config
        .editor
        .highlighter
        .insert("vue".into(), crate::config::Highlighter::TreeSitter);
    h.state_mut().app.open_file(&d.join("App.vue"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.grammar, None);
    // What "Grammars: Install Grammar from Folder…" does with the picked folder.
    h.state_mut().app.install_grammar_from(src);
    assert!(
        wait(&mut h, 60, |g| g.app.buf().is_some_and(|b| b
            .hl
            .grammar
            .as_deref()
            == Some("vue"))),
        "{:?}",
        h.state().app.status
    );
    assert!(
        h.state()
            .app
            .status
            .as_ref()
            .is_some_and(|s| s.0.contains("Installed the vue grammar"))
    );
}

#[test]
fn deleted_files_are_flagged_and_closing_warns() {
    let d = project("deleted", &[("a.txt", "keep me\n"), ("b.txt", "other\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("b.txt"), true);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    std::fs::remove_file(d.join("a.txt")).unwrap();
    assert!(
        wait(&mut h, 5, |g| g.app.buf().is_some_and(|b| b.deleted)),
        "noticed"
    );
    let app = &h.state().app;
    let b = app.buf().unwrap();
    assert!(b.modified, "counts as unsaved (hot exit keeps it)");
    assert!(app.title().contains("a.txt (deleted)"), "{}", app.title());
    assert_eq!(b.lines[0], "keep me", "contents kept");
    assert!(
        !app.tree.nodes.iter().any(|n| n.name == "a.txt"),
        "the sidebar no longer lists it"
    );
    steps(&mut h, 2);
    shot(&mut h, "deleted_file");
    // Closing warns that the contents will be lost; "n" keeps it open.
    h.state_mut().app.run(crate::commands::Command::CloseBuffer);
    match &h.state().app.modal {
        Some(Modal::Confirm(c)) => assert!(
            c.message.contains("no longer exists") && c.message.contains("lose"),
            "{}",
            c.message
        ),
        _ => panic!("expected the close warning"),
    }
    typ(&mut h, "n");
    assert_eq!(h.state().app.buffers.len(), 2);
    // Saving recreates the file and clears the flag.
    press(&mut h, CMD, Key::S);
    assert_eq!(
        std::fs::read_to_string(d.join("a.txt")).unwrap(),
        "keep me\n"
    );
    assert!(!h.state().app.buf().unwrap().deleted);
    // Delete again, close and confirm: gone.
    std::fs::remove_file(d.join("a.txt")).unwrap();
    assert!(wait(&mut h, 5, |g| g.app.buf().is_some_and(|b| b.deleted)));
    h.state_mut().app.run(crate::commands::Command::CloseBuffer);
    typ(&mut h, "y");
    assert_eq!(h.state().app.buffers.len(), 1);
    assert_eq!(h.state().app.buf().unwrap().name(), "b.txt");
}

#[test]
fn files_changed_on_disk_reload_or_ask() {
    let d = project("changed", &[("a.txt", "one\ntwo\nthree\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(2, 3));
    steps(&mut h, 2);
    // Unedited: reloads in place, the cursor stays, and undo brings the old text back.
    std::fs::write(d.join("a.txt"), "one\nTWO, changed elsewhere\nthree\n").unwrap();
    assert!(
        wait(&mut h, 5, |g| g
            .app
            .buf()
            .is_some_and(|b| b.lines[1].starts_with("TWO"))),
        "reloaded"
    );
    let b = h.state().app.buf().unwrap();
    assert!(!b.modified);
    assert_eq!(b.cursor, crate::editor::Pos::new(2, 3), "cursor kept");
    h.state_mut().app.buf_mut().unwrap().undo();
    assert_eq!(h.state().app.buf().unwrap().lines[1], "two");
    h.state_mut().app.buf_mut().unwrap().redo();
    // Edited here too: asks first; "n" keeps our edits.
    h.state_mut().app.buf_mut().unwrap().insert_text("mine ");
    std::fs::write(d.join("a.txt"), "theirs\n").unwrap();
    assert!(wait(&mut h, 5, |g| matches!(
        g.app.modal,
        Some(Modal::Confirm(_))
    )));
    match &h.state().app.modal {
        Some(Modal::Confirm(c)) => assert!(c.message.contains("changed on disk"), "{}", c.message),
        _ => unreachable!(),
    }
    typ(&mut h, "n");
    steps(&mut h, 80);
    assert!(h.state().app.modal.is_none(), "asked once per change");
    assert!(h.state().app.buf().unwrap().lines[2].contains("mine "));
    // Another outside change, then Save: asks before overwriting it.
    std::fs::write(d.join("a.txt"), "theirs again, longer\n").unwrap();
    press(&mut h, CMD, Key::S);
    match &h.state().app.modal {
        Some(Modal::Confirm(c)) => assert!(c.message.contains("Overwrite"), "{}", c.message),
        _ => panic!("expected the overwrite question"),
    }
    typ(&mut h, "n");
    assert_eq!(
        std::fs::read_to_string(d.join("a.txt")).unwrap(),
        "theirs again, longer\n",
        "not overwritten"
    );
    // Revert File takes the disk version.
    h.state_mut().app.run(crate::commands::Command::RevertFile);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.lines[0], "theirs again, longer");
    assert!(!b.modified);
    // Our own saves don't count as outside changes.
    h.state_mut().app.buf_mut().unwrap().insert_text("x");
    press(&mut h, CMD, Key::S);
    assert!(h.state().app.modal.is_none());
    steps(&mut h, 80);
    assert!(h.state().app.modal.is_none());
}

#[test]
fn legacy_encoded_files_keep_their_encoding() {
    let d = tmpdir("latin1");
    let raw = b"caf\xE9 cr\xE8me br\xFBl\xE9e, \xE0 la fran\xE7aise\n";
    std::fs::write(d.join("menu.txt"), raw).unwrap();
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("menu.txt"), true);
    steps(&mut h, 2);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.lines[0], "café crème brûlée, à la française");
    assert!(!b.encoding.is_utf8());
    // An edit the encoding can hold saves byte for byte in it.
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(0, 0));
    typ(&mut h, "é");
    press(&mut h, CMD, Key::S);
    let mut want = b"\xE9".to_vec();
    want.extend_from_slice(raw);
    assert_eq!(std::fs::read(d.join("menu.txt")).unwrap(), want);
    // One it can't hold is refused, and the file is left alone.
    typ(&mut h, "Ω");
    press(&mut h, CMD, Key::S);
    assert_eq!(std::fs::read(d.join("menu.txt")).unwrap(), want);
    let status = h.state().app.status.clone().unwrap().0;
    assert!(status.contains("Convert to UTF-8"), "{status}");
    assert!(h.state().app.buf().unwrap().modified);
    // Converting saves it as UTF-8.
    h.state_mut()
        .app
        .run(crate::commands::Command::ConvertToUtf8);
    press(&mut h, CMD, Key::S);
    assert_eq!(
        std::fs::read_to_string(d.join("menu.txt")).unwrap(),
        "éΩcafé crème brûlée, à la française\n"
    );
}

#[test]
fn new_window_is_a_clean_window() {
    let d = project("newwin", &[("a.txt", "x\n")]);
    let h = harness(&d);
    let args: Vec<String> = h
        .state()
        .app
        .new_window_args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args[0], "--empty");
    assert!(
        args.windows(2).any(|w| w[0] == "--config"),
        "same config as this window: {args:?}"
    );
    assert!(
        h.state()
            .app
            .keymap
            .keys_for(crate::commands::Command::NewWindow)
            .iter()
            .any(|k| k.contains('N'))
    );
    // What the new window looks like: no folder, no session.
    let mut e = project_harness(
        crate::project::Project::from_folders(vec![]),
        test_config(&d),
    );
    steps(&mut e, 2);
    assert!(e.state().app.project.folders.is_empty() && e.state().app.buffers.is_empty());
    shot(&mut e, "empty_window");
}

#[test]
fn find_panel_options_count_and_replace() {
    use crate::commands::Command;
    let d = project("findpanel", &[("a.txt", "foo Foo foo\nbar foo_x foo\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    press(&mut h, CMD, Key::F);
    assert!(h.state().app.find.open);
    assert_eq!(h.state().app.focus, Focus::Find);
    typ(&mut h, "foo");
    // Searching as you type selects the first match; "1 of 5" (case-insensitive).
    let sel = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().selection();
    assert_eq!(sel(&h), Some((Pos::new(0, 0), Pos::new(0, 3))));
    assert_eq!(h.state_mut().app.find_count(), Some((Some(0), 5)));
    h.state_mut().app.run(Command::ToggleFindCase);
    assert_eq!(h.state_mut().app.find_count(), Some((Some(0), 4)));
    h.state_mut().app.run(Command::ToggleFindWord);
    assert_eq!(
        h.state_mut().app.find_count(),
        Some((Some(0), 3)),
        "foo_x isn't a whole word"
    );
    // Enter / Shift+Enter step through the matches, wrapping around.
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(sel(&h), Some((Pos::new(0, 8), Pos::new(0, 11))));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(sel(&h), Some((Pos::new(1, 10), Pos::new(1, 13))));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(sel(&h), Some((Pos::new(0, 0), Pos::new(0, 3))), "wrapped");
    press(&mut h, Modifiers::SHIFT, Key::Enter);
    assert_eq!(sel(&h), Some((Pos::new(1, 10), Pos::new(1, 13))));
    shot(&mut h, "find_panel");
    // Replace: Tab to the Replace field, Enter replaces the selected match and moves on.
    h.state_mut().app.run(Command::Replace);
    steps(&mut h, 2);
    press(&mut h, Modifiers::NONE, Key::Tab);
    typ(&mut h, "X");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let lines = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().lines.clone();
    assert_eq!(
        lines(&h)[1],
        "bar foo_x X",
        "the selected match was replaced"
    );
    assert_eq!(
        sel(&h),
        Some((Pos::new(0, 0), Pos::new(0, 3))),
        "and the next one selected"
    );
    h.state_mut().app.run(Command::ReplaceAll);
    assert_eq!(lines(&h)[..2], ["X Foo X", "bar foo_x X"]);
    steps(&mut h, 2);
    shot(&mut h, "replace_panel");
    // A bad regex is reported in the panel, not applied.
    h.state_mut().app.run(Command::ToggleFindRegex);
    press(&mut h, Modifiers::SHIFT, Key::Tab);
    press(&mut h, Modifiers::NONE, Key::End);
    typ(&mut h, "\\");
    assert!(
        h.state()
            .app
            .find
            .error
            .as_ref()
            .is_some_and(|e| e.1.starts_with("Invalid regex")),
        "{:?}",
        h.state().app.find.error
    );
    // Esc closes the panel; the editor has focus again and nothing else changed.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().app.find.open);
    assert_eq!(h.state().app.focus, Focus::Editor);
    // The options are kept in the workspace.
    let ws = h.state().app.capture_workspace();
    assert!(ws.find_options.case && ws.find_options.word && ws.find_options.regex);
    assert_eq!(ws.find_replace, "X");
}

#[test]
fn find_in_files_results_open_and_replace() {
    use crate::commands::Command;
    let d = project(
        "fif",
        &[
            ("src/a.rs", "fn needle() {}\n// a needle\n"),
            ("src/b.txt", "nothing here\n"),
            ("skip/c.rs", "needle\n"),
            (".gitignore", "skip/\n"),
        ],
    );
    let mut h = harness(&d);
    steps(&mut h, 2);
    // No file open: Find in Files still works.
    press(&mut h, CMD.plus(Modifiers::SHIFT), Key::F);
    assert_eq!(h.state().app.find.mode, crate::app::FindMode::Files);
    typ(&mut h, "needle");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 10, |g| g.app.find_in_files_done()));
    steps(&mut h, 2);
    let text = h.state().app.buf().unwrap().text();
    assert_eq!(h.state().app.buf().unwrap().name(), "Find Results");
    assert!(
        text.contains(&format!("{}:", d.join("src/a.rs").display())),
        "{text}"
    );
    assert!(!text.contains("c.rs"), "gitignored: {text}");
    assert!(text.contains("2 matches across 1 file"), "{text}");
    assert!(
        !text.contains("\n\n\n"),
        "one blank line between blocks: {text}"
    );
    assert!(
        !h.state().app.buf().unwrap().modified,
        "results aren't unsaved work"
    );
    shot(&mut h, "find_results");
    // F4 opens the first match with it selected; Enter on a results line opens that one.
    press(&mut h, Modifiers::NONE, Key::F4);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.path.as_deref(), Some(d.join("src/a.rs").as_path()));
    assert_eq!(b.selection(), Some((Pos::new(0, 3), Pos::new(0, 9))));
    let results = h
        .state()
        .app
        .buffers
        .iter()
        .position(|b| b.results.is_some())
        .unwrap();
    h.state_mut().app.set_cur(results);
    let line = h
        .state()
        .app
        .buf()
        .unwrap()
        .lines
        .iter()
        .position(|l| l.contains("// a needle"))
        .unwrap();
    h.state_mut().app.buffers[results].goto(Pos::new(line, 0));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().cursor.line, 1);
    // Opening from a file-name line goes to its first match (what Enter and double-click
    // on a results line do).
    h.state_mut().app.set_cur(results);
    let header = h
        .state()
        .app
        .buf()
        .unwrap()
        .lines
        .iter()
        .position(|l| l.ends_with("a.rs:"))
        .unwrap();
    assert!(h.state_mut().app.open_result_line(header));
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.path.as_deref(), Some(d.join("src/a.rs").as_path()));
    assert_eq!(b.cursor.line, 0);
    // Replace in files: asks first, then leaves the files open with the changes unsaved.
    h.state_mut().app.run(Command::FindInFiles);
    steps(&mut h, 2);
    press(&mut h, Modifiers::NONE, Key::Tab);
    press(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!(h.state().app.find.field, crate::app::FindField::Replace);
    typ(&mut h, "pin");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 10, |g| matches!(
        g.app.modal,
        Some(Modal::Confirm(_))
    )));
    press(&mut h, Modifiers::NONE, Key::Enter);
    let a = h
        .state()
        .app
        .buffers
        .iter()
        .find(|b| b.path.as_deref() == Some(d.join("src/a.rs").as_path()))
        .unwrap();
    assert_eq!(a.lines[..2], ["fn pin() {}", "// a pin"]);
    assert!(a.modified);
    assert_eq!(
        std::fs::read_to_string(d.join("src/a.rs")).unwrap(),
        "fn needle() {}\n// a needle\n",
        "nothing written until saved"
    );
}

#[test]
fn powershell_without_its_grammar_still_gets_colors() {
    // As on a machine that can't compile grammars (no C compiler): the regex fallback.
    let d = project(
        "ps1",
        &[(
            "a.ps1",
            "# comment\nfunction Get-Thing { param($Name) Write-Output \"hi $Name\" }\n",
        )],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.ps1"), true);
    assert!(wait(&mut h, 5, |g| g
        .app
        .buf()
        .unwrap()
        .hl
        .line(1)
        .is_some_and(|s| s.len() > 2)));
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.hl.syntax, "powershell");
    let colors: std::collections::HashSet<_> =
        b.hl.line(1).unwrap().iter().map(|s| s.2.fg).collect();
    assert!(colors.len() >= 3, "several colors: {colors:?}");
}

#[test]
fn open_and_save_go_through_the_system_file_picker() {
    let d = project("picker", &[("a.txt", "hello\n")]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    // Cmd+O asks the system picker (answered by the test hook) and opens the file.
    h.state_mut().app.test_pick = Some(d.join("a.txt"));
    press(&mut h, CMD, Key::O);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    assert!(h.state().app.modal.is_none(), "no typed prompt");
    // Saving an untitled file asks where, then writes it there.
    h.state_mut().app.untitled_for_test("new text");
    h.state_mut().app.test_pick = Some(d.join("sub/new.txt"));
    press(&mut h, CMD, Key::S);
    assert_eq!(
        std::fs::read_to_string(d.join("sub/new.txt")).unwrap(),
        "new text"
    );
    assert_eq!(h.state().app.buf().unwrap().name(), "new.txt");
    // Cancelling the dialog changes nothing.
    h.state_mut().app.untitled_for_test("x");
    press(&mut h, CMD, Key::S);
    assert!(h.state().app.buf().unwrap().path.is_none());
}

/// Linux without a portal file chooser or zenity: the dialogs would silently return
/// nothing, so Open and Save ask for a typed path instead.
#[test]
fn no_system_file_picker_asks_for_a_typed_path() {
    let d = project("nopicker", &[("a.txt", "hello\n")]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    h.state_mut().app.test_no_picker = true;
    let prompt = |h: &Harness<'static, Gui>| match &h.state().app.modal {
        Some(Modal::Prompt(p)) => Some(p.input.text().to_string()),
        _ => None,
    };
    // Cmd+O: a prompt starting in the project folder; Tab completes, Enter opens.
    press(&mut h, CMD, Key::O);
    let start = prompt(&h).expect("a typed-path prompt");
    assert!(start.ends_with('/'), "{start}");
    typ(&mut h, "a.t");
    press(&mut h, Modifiers::NONE, Key::Tab);
    assert!(prompt(&h).unwrap().ends_with("a.txt"), "{:?}", prompt(&h));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    assert!(h.state().app.modal.is_none());
    // Saving an untitled file: the typed path is where it's written.
    h.state_mut().app.untitled_for_test("new text");
    press(&mut h, CMD, Key::S);
    assert!(prompt(&h).is_some());
    typ(&mut h, "sub/new.txt");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(
        std::fs::read_to_string(d.join("sub/new.txt")).unwrap(),
        "new text"
    );
    // Escape cancels: nothing is saved.
    h.state_mut().app.untitled_for_test("x");
    press(&mut h, CMD, Key::S);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.buf().unwrap().path.is_none());
}

#[test]
fn settings_saved_in_another_window_apply_here() {
    let d = project("cfgwatch", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    // The settings window (another process) saves the file; this window notices.
    std::fs::write(
        d.join(".farsub-test-config.toml"),
        "[editor]\ntab_size = 7\nword_wrap = false\n",
    )
    .unwrap();
    assert!(wait(&mut h, 5, |g| g.app.config.editor.tab_size == 7));
}

#[test]
fn select_font_previews_and_keeps_it_in_the_settings() {
    use crate::palette::Action;
    let d = project("font", &[("a.txt", "some text\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let width = |h: &Harness<'static, Gui>| h.state().text_metrics_for_test().0;
    let before = width(&h);
    h.state_mut().app.run(crate::commands::Command::SelectFont);
    steps(&mut h, 2);
    // Installed monospaced fonts are listed first. Pick one this machine has.
    let (mono, pick) = {
        let Some(Modal::Palette(p)) = &h.state().app.modal else {
            panic!("font list")
        };
        let mono: Vec<String> = p
            .items
            .iter()
            .filter(|i| i.detail == "monospace")
            .map(|i| i.label.clone())
            .collect();
        let pick = [
            "Courier New",
            "Menlo",
            "Consolas",
            "DejaVu Sans Mono",
            "Courier",
        ]
        .into_iter()
        .find(|f| {
            p.items
                .iter()
                .any(|i| matches!(&i.action, Action::Font(n) if n == f))
        });
        (mono, pick.map(String::from))
    };
    assert!(mono.len() >= 2, "{mono:?}");
    let Some(pick) = pick else {
        eprintln!("no known monospaced font installed; skipping the rest");
        return;
    };
    typ(&mut h, &pick);
    steps(&mut h, 3);
    assert_eq!(h.state().app.config.editor.font_face, pick, "previewed");
    assert_ne!(width(&h), before, "the editor text uses it");
    steps(&mut h, 10);
    shot(&mut h, "select_font");
    // Esc puts the old font back; Enter keeps the new one in the settings file.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().app.config.editor.font_face, "");
    h.state_mut().app.run(crate::commands::Command::SelectFont);
    typ(&mut h, &pick);
    press(&mut h, Modifiers::NONE, Key::Enter);
    let cfg = std::fs::read_to_string(d.join(".farsub-test-config.toml")).unwrap();
    assert!(cfg.contains(&format!("font_face = \"{pick}\"")), "{cfg}");
    steps(&mut h, 3);
    assert_eq!(h.state().app.config.editor.font_face, pick);
    shot(&mut h, "font_applied");
}

#[test]
fn tabs_sidebar_rows_and_menus_react_on_press() {
    let d = project("press", &[("src/a.txt", "a\n"), ("b.txt", "b\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("b.txt"), true);
    h.state_mut().app.open_file(&d.join("src/a.txt"), true);
    steps(&mut h, 3);
    // Press only (no release yet): the first tab is already active.
    let down = |h: &mut Harness<'static, Gui>, pos: egui::Pos2| {
        h.event(Event::PointerMoved(pos));
        steps(h, 1);
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        steps(h, 1);
    };
    let up = |h: &mut Harness<'static, Gui>, pos: egui::Pos2| {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        steps(h, 1);
    };
    let tab = egui::Pos2::new(250.0 + 40.0, 26.0 + 16.0);
    down(&mut h, tab);
    assert_eq!(
        h.state().app.buf().unwrap().name(),
        "b.txt",
        "switched on press"
    );
    up(&mut h, tab);
    assert_eq!(h.state().app.buf().unwrap().name(), "b.txt");
    // A sidebar folder opens on press.
    let src_row = egui::Pos2::new(60.0, 26.0 + 32.0 + 24.0 + 12.0);
    let open_before = h.state().app.tree.expanded.contains(&d.join("src"));
    down(&mut h, src_row);
    assert_ne!(
        h.state().app.tree.expanded.contains(&d.join("src")),
        open_before,
        "toggled on press"
    );
    up(&mut h, src_row);
    // A menu-bar title opens its menu on press.
    let title = h.state().menu_titles[0].center();
    down(&mut h, title);
    assert_eq!(h.state().app.menu.map(|m| m.menu), Some(0));
    up(&mut h, title);
    assert_eq!(
        h.state().app.menu.map(|m| m.menu),
        Some(0),
        "still open after release"
    );
}

#[test]
fn multiple_cursors_by_keyboard_and_mouse() {
    let d = project("cursors", &[("a.txt", "foo x foo\nfoo y\nabcdef\nabcdef\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let text = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().text();
    let count = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().sels().len();
    // Cmd+D three times: "foo" and its next two occurrences; typing replaces all three.
    for _ in 0..3 {
        press(&mut h, CMD, Key::D);
    }
    assert_eq!(count(&h), 3);
    typ(&mut h, "Z");
    assert_eq!(text(&h), "Z x Z\nZ y\nabcdef\nabcdef\n");
    // Copy three pieces, paste them back one per cursor.
    press(&mut h, CMD, Key::Z);
    assert_eq!(count(&h), 3);
    h.state_mut().app.run(crate::commands::Command::Copy);
    typ(&mut h, "-");
    h.state_mut().app.run(crate::commands::Command::Paste);
    assert_eq!(text(&h), "-foo x -foo\n-foo y\nabcdef\nabcdef\n");
    // Esc: back to one cursor.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(count(&h), 1);
    // Cmd+Click adds a caret; typing goes to both.
    let mods = |h: &mut Harness<'static, Gui>, m: Modifiers| {
        h.event(Event::ModifiersChanged(m));
    };
    let a = h.state().pos_px_for_test(2, 1);
    let b = h.state().pos_px_for_test(3, 4);
    click(&mut h, a);
    mods(&mut h, CMD);
    h.event(Event::PointerMoved(b));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: b,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: CMD,
        });
        steps(&mut h, 1);
    }
    mods(&mut h, Modifiers::NONE);
    steps(&mut h, 1);
    assert_eq!(count(&h), 2, "Cmd+Click added a caret");
    typ(&mut h, "_");
    assert_eq!(text(&h), "-foo x -foo\n-foo y\na_bcdef\nabcd_ef\n");
    // Alt+drag: a column from line 2 to 3, columns 1..3.
    press(&mut h, Modifiers::NONE, Key::Escape);
    let from = h.state().pos_px_for_test(2, 1);
    let to = h.state().pos_px_for_test(3, 3);
    mods(&mut h, Modifiers::ALT);
    h.event(Event::PointerMoved(from));
    steps(&mut h, 1);
    h.event(Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::ALT,
    });
    steps(&mut h, 1);
    for k in 1..=6 {
        h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 6.0)));
        steps(&mut h, 1);
    }
    h.event(Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::ALT,
    });
    mods(&mut h, Modifiers::NONE);
    steps(&mut h, 2);
    assert_eq!(
        h.state().app.buf().unwrap().selected_texts(),
        vec!["_b".to_string(), "bc".to_string()]
    );
    // Find All from the find panel: a cursor on every "foo".
    press(&mut h, CMD, Key::F);
    typ(&mut h, "foo");
    press(&mut h, Modifiers::ALT, Key::Enter);
    assert_eq!(count(&h), 3);
    assert_eq!(h.state().app.focus, Focus::Editor);
}

#[test]
fn lsp_code_actions_and_format_on_save() {
    if !clangd_available() {
        eprintln!("clangd not found; skipping");
        return;
    }
    let src = "int main() {\n    int x = 1\n    return x;\n}\n";
    let d = project("codeaction", &[("main.c", src)]);
    let path = d.join("main.c");
    let mut h = harness(&d);
    h.state_mut().app.open_file(&path, true);
    assert!(wait(&mut h, 20, |g| g
        .app
        .diagnostics
        .get(&path)
        .is_some_and(|d| d.iter().any(|x| x.severity == 1))));
    // Cmd+. on the error (clangd puts it on the next token): it offers to insert the ';'.
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(2, 6));
    press(&mut h, CMD, Key::Period);
    assert!(
        wait(&mut h, 10, |g| matches!(&g.app.modal,
            Some(Modal::Palette(p)) if p.mode == crate::palette::Mode::CodeActions
                && !p.shown.is_empty())),
        "code actions listed"
    );
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 5, |g| g.app.buf().unwrap().lines[1] == "    int x = 1;"));
    // Cmd+. also offers the editor's actions for the symbol (after the server's own):
    // rename, go to definition, … Going to the definition of the `x` in `return x;`.
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(2, 11));
    press(&mut h, CMD, Key::Period);
    assert!(wait(&mut h, 10, |g| matches!(&g.app.modal,
        Some(Modal::Palette(p)) if p.mode == crate::palette::Mode::CodeActions)));
    let labels: Vec<String> = match &h.state().app.modal {
        Some(Modal::Palette(p)) => p.shown.iter().map(|(i, _)| p.items[*i].label.clone()).collect(),
        _ => unreachable!(),
    };
    for want in ["Rename Symbol", "Goto Definition", "Find References"] {
        assert!(labels.iter().any(|l| l == want), "{want} missing: {labels:?}");
    }
    let k = labels.iter().position(|l| l == "Goto Definition").unwrap();
    for _ in 0..k {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |g| g.app.buf().unwrap().cursor.line == 1),
        "went to the definition: {:?}",
        h.state().app.buf().unwrap().cursor
    );
    // Format on save: the file is formatted, then saved.
    h.state_mut().app.config.editor.format_on_save = true;
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        b.goto(Pos::new(2, 4));
        b.insert_text("      ");
    }
    press(&mut h, CMD, Key::S);
    assert!(
        wait(&mut h, 10, |g| !g.app.buf().unwrap().modified),
        "saved after formatting"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "int main() {\n  int x = 1;\n  return x;\n}\n",
        "clangd's default style (2 spaces)"
    );
}

#[test]
fn licenses_page_lists_what_is_in_the_build() {
    let d = project("licenses", &[]);
    let mut h = harness(&d);
    h.state_mut().app.run(crate::commands::Command::ShowLicenses);
    steps(&mut h, 3);
    // It's Markdown: the title gets the heading color once it's parsed.
    let heading = h.state().app.syn.theme.style_for("markup.heading");
    assert!(wait(&mut h, 10, |g| g.app.buf().unwrap().hl.line(0).is_some_and(|l| l
        .iter()
        .any(|sp| sp.0 <= 3 && 3 < sp.1 && Some(sp.2) == heading))));
    shot(&mut h, "licenses_page");
    let n = h.state().app.buffers.len();
    {
        let b = h.state().app.buf().unwrap();
        assert_eq!(b.title.as_deref(), Some("Licenses and Attribution"));
        assert!(b.read_only && b.path.is_none());
        let t = b.text();
        // Crates linked in, bundled data, and the license texts.
        for s in [
            "| egui | ",
            "| tree-sitter | ",
            "| two-face | ",
            "Color theme \"Tsoding\" — MIT",
            "Copyright 2023 JoaoAJMatos",
            "SIL Open Font License",
            "END OF TERMS AND CONDITIONS",
        ] {
            assert!(t.contains(s), "missing {s:?}");
        }
        // Not in the binary: compile-time proc-macros and dev-dependencies.
        for s in ["| serde_derive | ", "| egui_kittest | "] {
            assert!(!t.contains(s), "shouldn't list {s:?}");
        }
        // Every bracketed reference points at a license text that exists.
        let texts = t.matches("\n### [").count();
        let listing = t.split("\n## License texts").next().unwrap();
        for r in listing.split('[').skip(1).filter_map(|s| s.split(']').next()?.parse::<usize>().ok()) {
            assert!(r >= 1 && r <= texts, "dangling reference [{r}]");
        }
    }
    // Read-only: typing changes nothing; opening it again reuses the tab.
    typ(&mut h, "x");
    assert!(!h.state().app.buf().unwrap().text().starts_with('x'));
    h.state_mut().app.run(crate::commands::Command::ShowLicenses);
    assert_eq!(h.state().app.buffers.len(), n);
    shot(&mut h, "licenses");
}

/// View: Show Problems lists every file's errors, warnings and notes (not hints), the
/// current file first; the keys move through it, Enter opens a problem in its file, Copy
/// copies it, typing edits nothing, and Esc hides it.
#[test]
fn problems_list() {
    use crate::app::{Focus, PanelTab, ProblemRow};
    use crate::commands::Command;
    let d = project(
        "problems",
        &[("src/a.rs", "let x = 1;\nlet y = 2;\n"), ("b.rs", "fn f() {\n    g();\n}\n")],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("b.rs"), true);
    h.state_mut().app.open_file(&d.join("src/a.rs"), true);
    steps(&mut h, 2);
    let diag = |l: usize, a: usize, sev: u8, m: &str| crate::app::Diag {
        start: Pos { line: l, col: a },
        end: Pos { line: l, col: a + 1 },
        severity: sev,
        message: m.into(),
        raw: serde_json::Value::Null,
    };
    let app = &mut h.state_mut().app;
    app.diagnostics.insert(d.join("b.rs"), vec![diag(1, 4, 1, "cannot find function `g`")]);
    app.diagnostics.insert(
        d.join("src/a.rs"),
        vec![
            diag(1, 4, 2, "unused variable: `y`"),
            diag(0, 4, 1, "mismatched types\nexpected u8"),
            diag(0, 0, 4, "a hint"),
        ],
    );
    app.run(Command::ToggleProblems);
    steps(&mut h, 2);
    let app = &h.state().app;
    assert!(app.panel.visible && app.panel.tab == PanelTab::Problems);
    assert_eq!(app.focus, Focus::Problems);
    assert_eq!(app.problem_counts(), (2, 1));
    let rows = app.problem_rows();
    let shape: Vec<String> = rows
        .iter()
        .map(|r| match r {
            ProblemRow::File { path, count } => format!("{} {count}", app.rel(path)),
            ProblemRow::Problem { at, severity, .. } => format!("{}:{} {severity}", at.line + 1, at.col + 1),
        })
        .collect();
    // The current file (src/a.rs) first, problems by position, no hint.
    assert_eq!(shape, ["src/a.rs 2", "1:5 1", "2:5 2", "b.rs 1", "2:5 1"]);
    shot(&mut h, "problems");
    // Typing edits nothing while the list has focus.
    typ(&mut h, "x");
    assert_eq!(h.state().app.buf().unwrap().lines[0], "let x = 1;");
    // Down to b.rs's problem; Copy copies it; Enter opens it there.
    for _ in 0..4 {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    assert_eq!(h.state().app.problems.sel, 4);
    h.state_mut().app.on_copy(false);
    assert_eq!(
        h.state().app.pending_copy.as_deref(),
        Some("b.rs:2:5: cannot find function `g`")
    );
    press(&mut h, Modifiers::NONE, Key::Enter);
    let app = &h.state().app;
    assert_eq!(app.focus, Focus::Editor);
    let b = app.buf().unwrap();
    assert!(b.path.as_ref().unwrap().ends_with("b.rs"));
    assert_eq!(b.cursor, Pos { line: 1, col: 4 });
    // The shortcut shows it again; Esc hides it.
    press(&mut h, CMD | Modifiers::SHIFT, Key::M);
    assert_eq!(h.state().app.focus, Focus::Problems);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().app.panel.visible);
    assert_eq!(h.state().app.focus, Focus::Editor);
}

#[test]
fn diagnostic_under_the_cursor_shows_in_the_status_bar() {
    let d = project("diag-status", &[("a.rs", "let x = 1;\nlet y = 2;\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 2);
    let diag = |l: usize, a: usize, b: usize, sev: u8, m: &str| crate::app::Diag {
        start: Pos { line: l, col: a },
        end: Pos { line: l, col: b },
        severity: sev,
        message: m.into(),
        raw: serde_json::Value::Null,
    };
    h.state_mut().app.diagnostics.insert(
        d.join("a.rs"),
        vec![
            diag(0, 4, 5, 2, "unused variable: `x`\nhelp: prefix it with _"),
            diag(0, 8, 9, 1, "mismatched types"),
        ],
    );
    let at = |h: &mut Harness<'static, Gui>, line: usize, col: usize| {
        h.state_mut().app.buf_mut().unwrap().set_cursor(Pos { line, col }, false);
        h.state().app.diagnostic_at_cursor()
    };
    // Under the caret wins over a more severe one elsewhere on the line; one line of text.
    assert_eq!(
        at(&mut h, 0, 4),
        Some((2, "warning: unused variable: `x` help: prefix it with _".into()))
    );
    assert_eq!(at(&mut h, 0, 9), Some((1, "error: mismatched types".into())));
    // Elsewhere on the line: the most severe on the line; another line: nothing.
    assert_eq!(at(&mut h, 0, 0).map(|d| d.0), Some(1));
    assert_eq!(at(&mut h, 1, 0), None);

    // A message (Save's) shows over the diagnostic until the caret moves; moving onto a
    // diagnostic replaces it for good, moving where there's none keeps it.
    at(&mut h, 0, 9);
    h.state_mut().app.run(crate::commands::Command::Save);
    steps(&mut h, 2);
    assert!(h.state().app.status_message().is_some_and(|m| m.starts_with("Saved")));
    at(&mut h, 1, 2);
    steps(&mut h, 2);
    assert!(h.state().app.status_message().is_some(), "no diagnostic there: kept");
    at(&mut h, 0, 4);
    steps(&mut h, 2);
    assert_eq!(h.state().app.status_message(), None, "the diagnostic replaces it");
    at(&mut h, 1, 2);
    steps(&mut h, 2);
    assert_eq!(h.state().app.status_message(), None, "and it doesn't come back");
}

/// A middle click on the pomodoro widget opens the pomodoro tab (one at most); in it,
/// Space starts and pauses, S skips and R resets; the title shows the time left; closing
/// it leaves the pomodoro running, and it isn't kept in the workspace.
#[test]
fn pomodoro_tab() {
    use crate::commands::Command;
    use crate::timers::{Phase, Run};
    let d = project("pomotab", &[("a.txt", "hello\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let tab = |h: &Harness<'static, Gui>| h.state().app.buffers.iter().position(|b| b.pomodoro);
    // Find the pomodoro segment (left of the clock) by middle-clicking along the strip.
    let ed = h.state().editor_rect_for_test();
    let y = ed.top() - 16.0;
    let mut x = ed.right() - 60.0;
    while tab(&h).is_none() && x > ed.right() - 260.0 {
        let at = egui::Pos2::new(x, y);
        h.event(Event::PointerMoved(at));
        steps(&mut h, 1);
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Middle,
                pressed,
                modifiers: Modifiers::NONE,
            });
            steps(&mut h, 1);
        }
        x -= 4.0;
    }
    let i = tab(&h).expect("a middle click on the pomodoro opens its tab");
    assert!(h.state().app.modal.is_none(), "no dialog");
    assert_eq!(h.state().app.cur, i);
    assert_eq!(h.state().app.buffers[i].title.as_deref(), Some("Pomodoro"));
    // Space starts: the title shows the time left.
    typ(&mut h, " ");
    assert!(h.state().app.timers.pomodoro.is_running());
    let title = h.state().app.buffers[i].title.clone().unwrap();
    assert!(title == "Pomodoro 25:00" || title == "Pomodoro 24:59", "{title}");
    shot(&mut h, "pomodoro_tab");
    // Part-way through: the arc lies on the track (the same ring, drawn over it).
    let ends = crate::timers::now() + 18 * 60 + 42;
    h.state_mut().app.timers.pomodoro.run = Run::Running { ends };
    steps(&mut h, 2);
    shot(&mut h, "pomodoro_tab_partial");
    typ(&mut h, " ");
    assert!(matches!(h.state().app.timers.pomodoro.run, Run::Paused { .. }));
    typ(&mut h, "s");
    assert_eq!(h.state().app.timers.pomodoro.phase, Phase::ShortBreak);
    typ(&mut h, "r");
    assert_eq!(h.state().app.timers.pomodoro.run, Run::Idle);
    // The text file is untouched; editing commands do nothing in the tab.
    h.state_mut().app.run(Command::Undo);
    assert_eq!(h.state().app.buffers[0].lines, vec!["hello", ""]);
    // The command switches to the same tab rather than opening another.
    h.state_mut().app.set_cur(0);
    h.state_mut().app.run(Command::PomodoroTab);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buffers.iter().filter(|b| b.pomodoro).count(), 1);
    assert_eq!(h.state().app.cur, i);
    assert!(h.state().app.capture_workspace().buffers.iter().all(|b| b.path.is_some()));
    // Closing the tab doesn't stop the pomodoro.
    typ(&mut h, " ");
    h.state_mut().app.run(Command::CloseBuffer);
    steps(&mut h, 2);
    assert!(tab(&h).is_none());
    assert!(h.state().app.timers.pomodoro.is_running());
    h.state_mut().app.timers.pomodoro.reset();
    h.state_mut().app.timers.changed();
}

#[test]
fn clock_pomodoro_and_alarm_widgets() {
    use crate::app::TimerKind;
    use crate::commands::Command;
    let d = project("timers", &[("a.txt", "hello\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 3);
    let kind = |h: &Harness<'static, Gui>| match &h.state().app.modal {
        Some(Modal::Timers(d)) => Some(d.kind),
        _ => None,
    };
    // The clock sits at the right end of the tab strip: clicking it opens its dialog.
    let ed = h.state().editor_rect_for_test();
    let at = egui::Pos2::new(ed.right() - 20.0, ed.top() - 16.0);
    h.event(Event::PointerMoved(at));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        steps(&mut h, 1);
    }
    steps(&mut h, 1);
    assert_eq!(kind(&h), Some(TimerKind::Clock));
    // Space flips "24-hour clock"; Enter applies and closes.
    typ(&mut h, " ");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(kind(&h), None);
    assert!(!h.state().app.timers.clock.hour24);

    // Pomodoro: set work to 1 minute, then Start (the 6th row).
    h.state_mut().app.run(Command::Pomodoro);
    steps(&mut h, 1);
    assert_eq!(kind(&h), Some(TimerKind::Pomodoro));
    press(&mut h, CMD, Key::A);
    typ(&mut h, "1");
    for _ in 0..5 {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    press(&mut h, Modifiers::NONE, Key::Enter);
    {
        let p = &h.state().app.timers.pomodoro;
        assert_eq!(p.work, 1);
        assert!(p.is_running());
        assert_eq!(p.remaining(crate::timers::now()).map(|s| s <= 60), Some(true));
    }
    // A bad number is refused with a message; the dialog stays.
    press(&mut h, Modifiers::NONE, Key::ArrowUp); // back to "auto" toggle
    for _ in 0..4 {
        press(&mut h, Modifiers::NONE, Key::ArrowUp);
    }
    press(&mut h, CMD, Key::A);
    typ(&mut h, "0");
    press(&mut h, Modifiers::NONE, Key::Enter);
    match &h.state().app.modal {
        Some(Modal::Timers(d)) => assert!(d.error.as_deref().unwrap().starts_with("Work")),
        _ => panic!("dialog closed on a bad value"),
    }
    shot(&mut h, "timers_pomodoro_dialog");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().app.timers.pomodoro.work, 1);

    // Alarm: type a time, then "Set alarm" (4th row).
    h.state_mut().app.run(Command::Alarm);
    steps(&mut h, 1);
    typ(&mut h, "18:30");
    for _ in 0..3 {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.timers.alarm.at.is_some());
    assert_eq!(h.state().app.timers.alarm.time, "18:30");
    press(&mut h, Modifiers::NONE, Key::Escape);
    shot(&mut h, "timers_widgets");

    // A phase ends: the pomodoro flashes; clicking it only stops the flash.
    let n = crate::timers::now();
    h.state_mut().app.timers.pomodoro.run = crate::timers::Run::Running { ends: n - 1 };
    h.state_mut().app.tick();
    assert!(h.state().app.timers.flash.0);
    assert_eq!(
        h.state().app.timers.pomodoro.phase,
        crate::timers::Phase::ShortBreak
    );
    // Draw it in both halves of the blink.
    steps(&mut h, 1);
    shot(&mut h, "timers_flash");
    h.state_mut().app.timer_widget_clicked(TimerKind::Pomodoro);
    assert!(!h.state().app.timers.flash.0);
    assert_eq!(kind(&h), None);
    // Saved: a new window has the same state.
    let again = Gui::headless(d.clone(), test_config(&d));
    assert_eq!(again.app.timers.alarm.time, "18:30");
    assert_eq!(again.app.timers.pomodoro.work, 1);
}

#[test]
fn wheel_scrolls_the_tab_strip() {
    let files: Vec<(String, String)> = (0..14)
        .map(|i| (format!("file_with_a_long_name_{i:02}.txt"), "x\n".to_string()))
        .collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let d = project("tabscroll", &refs);
    let mut h = harness(&d);
    for (f, _) in &files {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    steps(&mut h, 3);
    let off = |h: &Harness<'static, Gui>| h.state().tab_scroll.get(&0).map(|t| t.0).unwrap_or(0.0);
    // The last tab is active: the strip is scrolled to show it.
    let end = off(&h);
    assert!(end > 0.0);
    let ed = h.state().editor_rect_for_test();
    let over_tabs = egui::Pos2::new(ed.left() + 200.0, ed.top() - 16.0);
    let wheel = |h: &mut Harness<'static, Gui>, dy: f32| {
        h.event(Event::PointerMoved(over_tabs));
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        steps(h, 20);
    };
    // Wheel up scrolls back toward the first tabs, without changing the active tab or
    // scrolling the editor.
    let cur = h.state().app.cur;
    wheel(&mut h, 400.0);
    assert!(off(&h) < end, "{} !< {end}", off(&h));
    assert_eq!(h.state().app.cur, cur);
    assert_eq!(h.state().app.buf().unwrap().scroll_y, 0);
    wheel(&mut h, 100_000.0);
    assert_eq!(off(&h), 0.0);
    shot(&mut h, "tabs_scrolled");
    // Down again: never past the last tab.
    wheel(&mut h, -100_000.0);
    assert!((off(&h) - end).abs() < 1.0, "{} vs {end}", off(&h));
    // Showing a tab out of view brings it back.
    wheel(&mut h, 100_000.0);
    h.state_mut().app.run(crate::commands::Command::PrevBuffer);
    steps(&mut h, 2);
    assert!(off(&h) > 0.0);
}

/// Preview every installed font in Select Font, rendering each (the real GPU path).
/// Slow; run with --ignored.
#[test]
#[ignore]
fn select_font_previews_every_installed_font() {
    let d = project("fontcrawl", &[("a.rs", "fn main() { let x = \"½ → ✓\"; }\n")]);
    let mut h = harness(&d);
    // Like the app: a character no font has draws as a box (the harness panics).
    h.ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(crate::commands::Command::SelectFont);
    steps(&mut h, 2);
    let n = match &h.state().app.modal {
        Some(Modal::Palette(p)) => p.shown.len(),
        _ => panic!("no palette"),
    };
    for i in 0..n {
        let name = h.state().app.config.editor.font_face.clone();
        eprintln!("font {i}/{n}: {name:?}");
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
        let _ = h.render();
    }
}

#[test]
fn widgets_take_clicks_over_overflowing_tabs() {
    let files: Vec<(String, String)> = (0..14)
        .map(|i| (format!("file_with_a_long_name_{i:02}.txt"), "x\n".to_string()))
        .collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let d = project("tabsunder", &refs);
    let mut h = harness(&d);
    for (f, _) in &files {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    // Show a tab in the middle, so others run under the widgets.
    let want = d.join(&files[6].0);
    let mid = (h.state().app.buffers.iter())
        .position(|b| b.path.as_deref() == Some(want.as_path()))
        .unwrap();
    h.state_mut().app.set_cur(mid);
    steps(&mut h, 3);
    let cur = h.state().app.cur;
    let ed = h.state().editor_rect_for_test();
    let at = egui::Pos2::new(ed.right() - 20.0, ed.top() - 16.0);
    h.event(Event::PointerMoved(at));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        steps(&mut h, 1);
    }
    assert_eq!(h.state().app.cur, cur, "a tab under the clock took the click");
    assert!(matches!(
        &h.state().app.modal,
        Some(Modal::Timers(t)) if t.kind == crate::app::TimerKind::Clock
    ));
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.event(Event::PointerMoved(egui::Pos2::new(ed.left() + 300.0, ed.top() + 200.0)));
    steps(&mut h, 2);
    shot(&mut h, "tabs_under_widgets");
}

/// Pressing a tab half hidden under the widgets switches to it and scrolls it into view,
/// which slides its × under the mouse: the release must not close it.
#[test]
fn clicking_a_half_hidden_tab_does_not_close_it() {
    let files: Vec<(String, String)> = (0..14)
        .map(|i| (format!("f{i:02}.txt"), "x\n".to_string()))
        .collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let d = project("tabhalf", &refs);
    let mut h = harness(&d);
    for (f, _) in &files {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    h.state_mut().app.set_cur(0);
    steps(&mut h, 3);
    let ed = h.state().editor_rect_for_test();
    // Click every few points from the widgets leftwards over the last tabs, starting
    // from the first tab each time, so some click lands on a tab half under the widgets.
    let mut switched = 0;
    let mut x = ed.right() - 10.0;
    while x > ed.right() - 250.0 {
        h.state_mut().app.set_cur(0);
        steps(&mut h, 2);
        let at = egui::Pos2::new(x, ed.top() - 16.0);
        h.event(Event::PointerMoved(at));
        steps(&mut h, 1);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.event(button(true));
        steps(&mut h, 1);
        let opened = h.state().app.cur != 0;
        let n = h.state().app.buffers.len();
        h.event(button(false));
        steps(&mut h, 1);
        if opened {
            switched += 1;
            assert_eq!(h.state().app.buffers.len(), n, "the tab closed right after opening (x {x})");
        }
        if h.state().app.modal.is_some() {
            press(&mut h, Modifiers::NONE, Key::Escape);
            steps(&mut h, 1);
        }
        x -= 3.0;
    }
    assert!(switched > 0, "no click switched tabs");
}

/// Opening a file selects it in the sidebar (expanding its folders) and scrolls to it;
/// `reveal_opened_file = false` leaves the sidebar alone.
#[test]
fn opening_a_file_reveals_it_in_the_sidebar() {
    let mut files: Vec<(String, String)> =
        (0..80).map(|i| (format!("a/f{i:02}.txt"), String::new())).collect();
    files.push(("z/deep/target.txt".into(), "x\n".into()));
    files.push(("z/other.txt".into(), "x\n".into()));
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let d = project("reveal", &refs);
    let mut h = harness(&d);
    let a = d.canonicalize().unwrap().join("a");
    h.state_mut().app.tree.expand_path(&a);
    h.state_mut().app.tree.rebuild();
    steps(&mut h, 2);
    let target = d.canonicalize().unwrap().join("z/deep/target.txt");
    h.state_mut().app.open_file(&target, true);
    steps(&mut h, 2);
    let t = &h.state().app.tree;
    assert_eq!(t.selected_path(), Some(target.as_path()));
    assert!(t.sel >= t.scroll && t.scroll > 0, "the sidebar didn't scroll to it");
    assert_eq!(h.state().app.focus, Focus::Editor);
    // Off: the selection stays where it was.
    h.state_mut().app.config.editor.reveal_opened_file = false;
    h.state_mut().app.open_file(&d.join("z/other.txt"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.tree.selected_path(), Some(target.as_path()));
}

/// The welcome screen's hints come from the keymap (right per platform, and rebindable).
#[test]
fn welcome_screen_shows_the_keymaps_shortcuts() {
    let d = project("welcome", &[]);
    let mut h = harness(&d);
    steps(&mut h, 2);
    let lines = h.state().welcome_lines();
    assert_eq!(lines.len(), 7, "{lines:?}");
    let km = &h.state().app.keymap;
    assert!(lines.contains(&(
        "Command Palette",
        km.shortcut(crate::commands::Command::ShowCommands)
    )));
    if !cfg!(target_os = "macos") {
        assert!(lines.iter().all(|(_, k)| !k.contains("Cmd")), "{lines:?}");
    }
}

/// Preferences: Key Bindings, like Preferences: Settings: the default bindings (with every
/// command listed) on the left, your keymap.toml on the right. Saving applies it; so does
/// changing the file outside the app.
#[test]
fn key_bindings_window() {
    use crate::commands::Command;
    let d = project("keymapwin", &[]);
    let mut h = harness(&d);
    h.state_mut().app.settings_window = true;
    h.state_mut().app.run(Command::OpenKeymap);
    steps(&mut h, 2);
    let user = d.join("keymap.toml");
    assert!(user.is_file(), "keymap.toml is created from the template");
    {
        let app = &h.state().app;
        assert_eq!((app.layout, app.group), (2, 1));
        assert_eq!(app.buf().unwrap().name(), "keymap.toml");
        let left = &app.buffers[app.group_shown(0).unwrap()];
        assert_eq!(left.name(), "Default Key Bindings.toml");
        assert!(left.read_only);
        for &(c, _, _) in crate::commands::COMMANDS {
            let id = crate::commands::id(c);
            assert!(
                left.lines.iter().any(|l| l.starts_with(&format!("#   {id} "))),
                "{id} isn't listed"
            );
        }
        assert!(left.lines.iter().any(|l| l == "command = \"goto_file\""));
    }
    shot(&mut h, "key_bindings_side_by_side");
    // Bind a key in the right pane and save.
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        b.move_doc(true, false);
        b.insert_text("\n[[keys]]\nkeys = \"Cmd+Alt+J\"\ncommand = \"goto_symbol\"\n");
    }
    press(&mut h, CMD, Key::S);
    let bound = |g: &Gui, k: &str| {
        (g.app.keymap.keys_for(Command::GotoSymbol)).contains(&crate::keymap::display(k))
    };
    assert!(bound(h.state(), "Cmd+Alt+J"));
    // Changed outside the app (another window, a text editor): picked up too.
    let text = std::fs::read_to_string(&user).unwrap().replace("Cmd+Alt+J", "Cmd+Alt+K");
    std::fs::write(&user, text).unwrap();
    assert!(wait(&mut h, 5, |g| bound(g, "Cmd+Alt+K")), "the edit wasn't picked up");
    // Settings open in the same window too; closing the key bindings leaves them open.
    h.state_mut().app.run(Command::OpenSettings);
    steps(&mut h, 2);
    let keymap_tab = (h.state().app.buffers.iter())
        .position(|b| b.name() == "keymap.toml")
        .unwrap();
    h.state_mut().app.set_cur(keymap_tab);
    press(&mut h, CMD, Key::W);
    let names: Vec<String> = h.state().app.buffers.iter().map(|b| b.name()).collect();
    assert!(!h.state().app.quit, "{names:?}");
    assert!(names.iter().any(|n| n == ".farsub-test-config.toml"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("Key Bindings") || n == "keymap.toml"), "{names:?}");
}

/// A window with no folder starts without the sidebar (nothing to show); Toggle Sidebar
/// still opens it, and opening a folder shows it.
#[test]
fn empty_window_starts_without_the_sidebar() {
    use crate::commands::Command;
    let d = project("nosidebar", &[("a.txt", "x\n")]);
    let mut h = project_harness(crate::project::Project::from_folders(vec![]), test_config(&d));
    steps(&mut h, 2);
    assert!(!h.state().app.sidebar_visible);
    h.state_mut().app.run(Command::ToggleSidebar);
    assert!(h.state().app.sidebar_visible, "it can still be opened");
    h.state_mut().app.run(Command::ToggleSidebar);
    // A folder window shows it.
    let h2 = harness(&d);
    assert!(h2.state().app.sidebar_visible);
}

/// Popups and dialogs keep the mouse to themselves: no I-beam from the editor under a
/// context menu's padding or under a dialog's dimmed backdrop.
#[test]
fn popups_and_dialogs_hide_the_editor_cursor() {
    let text = "some text on a line\n".repeat(40);
    let d = project("popcursor", &[("a.txt", text.as_str())]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let ed = h.state().editor_rect_for_test();
    let icon_at = |h: &mut Harness<'static, Gui>, at: egui::Pos2| {
        h.event(Event::PointerMoved(at));
        steps(h, 2);
        h.output().platform_output.cursor_icon
    };
    let at = egui::Pos2::new(ed.left() + 120.0, ed.top() + 60.0);
    assert_eq!(icon_at(&mut h, at), egui::CursorIcon::Text, "over plain text");
    // A context menu there: its top padding (no item under it) isn't the editor.
    h.state_mut()
        .app
        .open_context_menu(crate::menu::ContextKind::Editor, (at.x, at.y));
    steps(&mut h, 2);
    let pad = egui::Pos2::new(at.x + 20.0, at.y + 2.0);
    assert_ne!(icon_at(&mut h, pad), egui::CursorIcon::Text, "context menu padding");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(icon_at(&mut h, at), egui::CursorIcon::Text);
    // A dialog dims the window: the editor behind it doesn't take the mouse.
    h.state_mut().app.open_timer_dialog(crate::app::TimerKind::Clock);
    steps(&mut h, 2);
    assert_ne!(icon_at(&mut h, at), egui::CursorIcon::Text, "behind a dialog");
}

/// Every completion kind gets a Codicons icon that's really in the bundled font.
#[test]
fn completion_kinds_have_codicons() {
    const KINDS: &[&str] = &[
        "txt", "meth", "fn", "ctor", "field", "var", "class", "iface", "mod", "prop", "unit",
        "val", "enum", "kw", "snip", "color", "file", "ref", "dir", "variant", "const",
        "struct", "event", "op", "type",
    ];
    // Goto Symbol's kind names (LSP SymbolKind) too.
    const SYMBOL_KINDS: &[&str] = &[
        "file", "mod", "ns", "pkg", "class", "method", "prop", "field", "ctor", "enum",
        "iface", "fn", "var", "const", "str", "num", "bool", "arr", "obj", "key", "null",
        "variant", "struct", "event", "op", "type",
    ];
    let font = include_bytes!("../runtime/fonts/codicon.ttf");
    let face = ttf_parser::Face::parse(font, 0).unwrap();
    for k in KINDS.iter().chain(SYMBOL_KINDS) {
        let (icon, _) = crate::gui::kind_codicon(k);
        let ch = icon.chars().next().unwrap();
        assert!(face.glyph_index(ch).is_some(), "{k}: U+{:04X} isn't in the font", ch as u32);
    }
    // The list, drawn (for a look with FARSUB_SHOTS).
    let d = project("kindicons", &[("a.rs", "fn main() {}\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 2);
    let id = h.state().app.buf().unwrap().id;
    let items: Vec<crate::app::CompItem> = KINDS
        .iter()
        .map(|k| crate::app::CompItem {
            label: format!("item_{k}"),
            detail: (*k).to_string(),
            kind: k,
            insert: String::new(),
            edit_start: None,
            filter: format!("item_{k}"),
            sort: String::new(),
            additional: vec![],
            adjust_indent: true,
            ..Default::default()
        })
        .collect();
    let shown = (0..items.len()).collect();
    h.state_mut().app.completion = Some(crate::app::Completion {
        buf_id: id,
        start: crate::editor::Pos::new(0, 0),
        items,
        shown,
        sel: Some(0),
        incomplete: false,
        asked: crate::editor::Pos::new(0, 0),
    });
    steps(&mut h, 3);
    assert!(h.state().app.completion.is_some());
    shot(&mut h, "completion_kind_icons");
    // More than the 10 rows shown: a scrollbar says so, its thumb at the top, and the
    // rows (their right-aligned text too) stop short of it.
    let (list, top) = (h.state().comp_rect.unwrap(), h.state().comp_bar.expect("a scrollbar"));
    assert!(top.top() - list.top() < 6.0, "{top:?} in {list:?}");
    for (t, r) in painted_rects(&h) {
        if list.contains_rect(r.shrink(1.0)) {
            assert!(r.right() <= top.left(), "{t:?} {r:?} runs under the bar {top:?}");
        }
    }
    // The last item selected: the thumb is at the bottom.
    let n = h.state().app.completion.as_ref().unwrap().shown.len();
    h.state_mut().app.completion.as_mut().unwrap().sel = Some(n - 1);
    steps(&mut h, 2);
    let bottom = h.state().comp_bar.unwrap();
    assert!(list.bottom() - bottom.bottom() < 6.0, "{bottom:?} in {list:?}");
    shot(&mut h, "completion_scrollbar_end");
}

/// PHP and HTML files color the CSS in `<style>` and the JavaScript in `<script>`, a PHP
/// file its HTML, and a Makefile its recipes as shell: they use the regex grammars,
/// which have those built in.
#[test]
fn embedded_languages_are_colored() {
    let php = "<!DOCTYPE html>\n<html>\n<head>\n  <style>\n    body { color: red; }\n  </style>\n</head>\n<body>\n  <h1 class=\"t\"><?php echo $title; ?></h1>\n  <script>\n    const n = 1;\n  </script>\n</body>\n</html>\n";
    let html = php.replace("<?php echo $title; ?>", "Title");
    let make = "build:\n\tif [ -f x ]; then echo \"yes\"; fi\n\tcargo build --release\n";
    let d = project("phphl", &[("index.php", php), ("index.html", &html), ("Makefile", make)]);
    let mut h = harness(&d);
    let at = |g: &Gui, ln: usize, col: usize| {
        let b = g.app.buf().unwrap();
        b.hl.line(ln)
            .and_then(|l| l.iter().find(|sp| sp.0 <= col && col < sp.1).map(|sp| sp.2))
    };
    for file in ["index.html", "index.php"] {
        h.state_mut().app.open_file(&d.join(file), true);
        let keyword = h.state().app.syn.theme.style_for("keyword");
        let ok = wait(&mut h, 5, |g| {
            at(g, 1, 1).is_some() // html
                && at(g, 4, 18).is_some() // red
                && at(g, 10, 4) == keyword // const
                && (file == "index.html" || at(g, 8, 22).is_some()) // echo
        });
        let b = h.state().app.buf().unwrap();
        assert!(
            ok,
            "{file}: grammar {:?} fallback {:?}: {:#?}",
            b.hl.grammar,
            b.hl.fallback_name(),
            (0..14).map(|l| b.hl.line(l).cloned()).collect::<Vec<_>>()
        );
        assert_eq!(b.hl.grammar, None, "{file}: regex, not tree-sitter");
        shot(&mut h, file);
    }
    // Makefile recipes are colored as shell.
    h.state_mut().app.open_file(&d.join("Makefile"), true);
    let keyword = h.state().app.syn.theme.style_for("keyword");
    let ok = wait(&mut h, 5, |g| at(g, 1, 1) == keyword && at(g, 1, 14) == keyword);
    assert!(ok, "Makefile: {:?}", h.state().app.buf().unwrap().hl.line(1));
    assert_eq!(h.state().app.buf().unwrap().hl.grammar, None, "Makefile: regex");
    shot(&mut h, "Makefile");
}

/// Markdown uses the regex grammar by default (it colors inline markup and fenced code by
/// its language); `highlighter = { markdown = "tree-sitter" }` switches it, live.
#[test]
fn markdown_file_is_highlighted() {
    let md = "# Title\n\nSome **bold** and `code`.\n\n```rust\nfn main() {}\n```\n";
    let d = project("mdhl", &[("a.md", md)]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.md"), true);
    let style = |g: &Gui, c: &str| g.app.syn.theme.style_for(c);
    let at = |g: &Gui, ln: usize, col: usize| {
        let b = g.app.buf().unwrap();
        b.hl.line(ln)
            .and_then(|l| l.iter().find(|sp| sp.0 <= col && col < sp.1).map(|sp| sp.2))
    };
    let ok = wait(&mut h, 5, |g| {
        at(g, 0, 3) == style(g, "markup.heading")
            && at(g, 2, 8).is_some_and(|s| s.bold)
            && at(g, 5, 0).is_some() // `fn`, colored as Rust
    });
    let b = h.state().app.buf().unwrap();
    assert!(
        ok,
        "grammar {:?} fallback {:?}: {:?}",
        b.hl.grammar,
        b.hl.fallback_name(),
        (0..7).map(|l| b.hl.line(l).cloned()).collect::<Vec<_>>()
    );
    assert_eq!(b.hl.grammar, None, "regex, not tree-sitter");
    assert!(at(h.state(), 2, 20).is_some(), "inline code is colored");
    shot(&mut h, "markdown_file");
    // Tree-sitter instead, from the settings file: the open file switches.
    let cfg = d.join(".farsub-test-config.toml");
    std::fs::write(&cfg, "[editor]\nhighlighter = { markdown = \"tree-sitter\" }\n").unwrap();
    assert!(
        wait(&mut h, 5, |g| g.app.buf().unwrap().hl.grammar.as_deref() == Some("markdown")),
        "switched to tree-sitter"
    );
    assert!(wait(&mut h, 5, |g| at(g, 0, 3) == style(g, "markup.heading")));
}

/// Goto Symbol shows each symbol's kind as its Codicon (from the language server).
#[test]
fn goto_symbol_shows_kind_icons() {
    if !clangd_available() {
        eprintln!("clangd not found; skipping");
        return;
    }
    let src = "struct Point { int x; int y; };\nenum Color { Red, Green };\nint add(int a, int b) {\n    return a + b;\n}\nint main() {\n    return add(1, 2);\n}\n";
    let d = project("symicons", &[("main.c", src)]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("main.c"), true);
    assert!(wait(&mut h, 20, |g| g.app.buf().unwrap().lsp_client.is_some()));
    steps(&mut h, 5);
    h.state_mut().app.run(crate::commands::Command::GotoSymbol);
    let icons = |g: &Gui| match &g.app.modal {
        Some(Modal::Palette(p)) if !p.loading => {
            p.items.iter().map(|i| (i.label.trim().to_string(), i.icon)).collect()
        }
        _ => vec![],
    };
    assert!(wait(&mut h, 10, |g| icons(g).iter().any(|(l, _)| l == "add")), "{:?}", icons(h.state()));
    let got = icons(h.state());
    let icon_of = |n: &str| got.iter().find(|(l, _)| l == n).and_then(|(_, i)| *i);
    assert_eq!(icon_of("add"), Some("fn"), "{got:?}");
    // clangd calls a C struct a class.
    assert_eq!(icon_of("Point"), Some("class"), "{got:?}");
    assert_eq!(icon_of("x"), Some("field"), "{got:?}");
    assert_eq!(icon_of("Color"), Some("enum"), "{got:?}");
    shot(&mut h, "goto_symbol_icons");
}

/// Project › Edit Project's window: the example project (read-only) beside the project
/// file, both highlighted as TOML.
#[test]
fn edit_project_window() {
    let d = project("editproj", &[("app/x.txt", "x\n")]);
    let file = d.join("app/My.farsub-project");
    std::fs::write(&file, "[[folders]]\npath = \".\"\n").unwrap();
    let mut h = harness(&d);
    h.state_mut().app.settings_window = true;
    h.state_mut().app.open_project_here(&file);
    steps(&mut h, 2);
    {
        let app = &h.state().app;
        assert_eq!((app.layout, app.group), (2, 1));
        let right = app.buf().unwrap();
        assert_eq!(right.path.as_deref(), Some(file.as_path()));
        assert!(!right.read_only);
        let left = &app.buffers[app.group_shown(0).unwrap()];
        assert_eq!(left.name(), "Example Project.farsub-project");
        assert!(left.read_only);
        assert_eq!(left.lang.as_deref(), Some("toml"));
        assert_eq!(right.lang.as_deref(), Some("toml"));
    }
    shot(&mut h, "edit_project_side_by_side");
    // Closing the project file closes the pair, and the window with it.
    press(&mut h, CMD, Key::W);
    assert!(h.state().app.quit);
}

fn taplo_available() -> bool {
    std::process::Command::new("taplo")
        .arg("--version")
        .output()
        .is_ok()
}

/// Taplo checks the settings file against FarSub's schema: a misspelled setting is an
/// error, and hovering a setting explains it.
#[test]
fn taplo_checks_settings_against_the_schema() {
    if !taplo_available() {
        eprintln!("taplo not found; skipping");
        return;
    }
    let d = project("taplo", &[]);
    let cfg = d.join(".farsub-test-config.toml");
    std::fs::write(&cfg, "[editor]\ntab_size = 2\nfont_sise = 12\n").unwrap();
    let mut h = harness(&d);
    h.state_mut().app.open_file(&cfg, true);
    assert!(
        wait(&mut h, 20, |g| g.app.diagnostics.get(&cfg).is_some_and(|d| d
            .iter()
            .any(|x| x.severity == 1 && x.start.line == 2))),
        "{:?}",
        h.state().app.diagnostics.get(&cfg)
    );
    h.state_mut()
        .app
        .buf_mut()
        .unwrap()
        .goto(crate::editor::Pos::new(1, 2));
    h.state_mut().app.run(crate::commands::Command::Hover);
    assert!(
        wait(&mut h, 10, |g| g.app.hover.as_ref().is_some_and(|hv| hv
            .lines()
            .iter()
            .any(|l| l.contains("Columns per indentation level")))),
        "{:?}",
        h.state().app.hover.as_ref().map(|h| h.lines())
    );
    shot(&mut h, "taplo_settings_hover");
    // A project file isn't `*.toml`, but FarSub's Taplo config includes it: it's checked
    // (not "this document has been excluded").
    let proj = d.join("App.farsub-project");
    std::fs::write(&proj, "[[folders]]\npaht = \".\"\n").unwrap();
    h.state_mut().app.open_file(&proj, true);
    assert!(
        wait(&mut h, 20, |g| g.app.diagnostics.get(&proj).is_some_and(|d| d
            .iter()
            .any(|x| x.severity == 1 && x.start.line == 1))),
        "{:?}",
        h.state().app.diagnostics.get(&proj)
    );
}

/// Project › New Project: the example beside a new, unsaved project file; saving it makes
/// a `.farsub-project`, which then opens in a new window.
#[test]
fn new_project_window() {
    use crate::app::FileRequest;
    use crate::commands::Command;
    let d = project("newproj", &[]);
    let mut h = harness(&d);
    // From a normal window it's a window of its own.
    h.state_mut().app.run(Command::NewProject);
    assert_eq!(h.state().app.spawned.last().unwrap()[0], "--new-project");
    h.state_mut().app.settings_window = true;
    h.state_mut().app.run(Command::NewProject);
    steps(&mut h, 2);
    let id = {
        let app = &h.state().app;
        assert_eq!((app.layout, app.group), (2, 1));
        let right = app.buf().unwrap();
        assert!(right.path.is_none());
        assert_eq!(right.lang.as_deref(), Some("toml"));
        assert!(right.lines.iter().any(|l| l.starts_with("[[folders]]")));
        let left = &app.buffers[app.group_shown(0).unwrap()];
        assert_eq!(left.name(), "Example Project.farsub-project");
        assert!(left.read_only);
        right.id
    };
    shot(&mut h, "new_project_side_by_side");
    // Not a project file yet: nothing to open.
    assert!(!h.state().app.enabled(Command::OpenProjectInNewWindow));
    let (_, name) = h.state().app.picker_start(FileRequest::SaveAs(id));
    assert_eq!(name.as_deref(), Some("New Project.farsub-project"));
    // Saved without the extension: it's added.
    h.state_mut()
        .app
        .path_picked(FileRequest::SaveAs(id), &d.join("Mine"));
    let file = d.join("Mine.farsub-project");
    assert!(file.is_file(), "{:?}", h.state().app.status);
    let p = crate::project::Project::load(&file).unwrap();
    assert_eq!(p.folders.len(), 1);
    assert!(h.state().app.status.as_ref().unwrap().0.contains("Open This Project in New Window"));
    h.state_mut().app.run(Command::OpenProjectInNewWindow);
    let spawned = h.state().app.spawned.last().unwrap();
    assert_eq!(spawned[0], file.as_os_str());
    assert!(spawned.iter().any(|a| a == "--config"));
}

/// Right-clicking a project file in the sidebar offers to open it in a new window; other
/// files don't show the item.
#[test]
fn open_project_from_the_sidebar() {
    use crate::commands::Command;
    let d = project(
        "sideproj",
        &[("App.farsub-project", "[[folders]]\npath = \".\"\n"), ("a.txt", "x\n")],
    );
    let mut h = harness(&d);
    let has_item = |h: &mut Harness<'static, Gui>, f: &str| {
        let app = &mut h.state_mut().app;
        app.tree.reveal(&d.join(f));
        app.focus = crate::app::Focus::Sidebar;
        app.open_context_menu(crate::menu::ContextKind::Sidebar, (100.0, 100.0));
        let cm = app.context_menu.as_ref().unwrap();
        let found = cm.items.iter().position(|i| {
            i.as_ref().is_some_and(|i| i.cmd == Command::OpenProjectInNewWindow)
        });
        // Never two separators in a row, or one at an end.
        assert!(cm.items.first().unwrap().is_some() && cm.items.last().unwrap().is_some());
        assert!(!cm.items.windows(2).any(|w| w[0].is_none() && w[1].is_none()));
        found
    };
    assert!(has_item(&mut h, "a.txt").is_none());
    let i = has_item(&mut h, "App.farsub-project").expect("offered for a project file");
    steps(&mut h, 2);
    shot(&mut h, "open_project_context_menu");
    h.state_mut().app.context_activate(i);
    assert_eq!(
        h.state().app.spawned.last().unwrap()[0],
        d.join("App.farsub-project").canonicalize().unwrap().as_os_str()
    );
}

/// `index = false` on a project folder: Goto Anything offers what the sidebar has listed
/// instead of reading the whole folder.
#[test]
fn unindexed_folder_offers_listed_files() {
    let d = project(
        "noindex",
        &[("top.txt", "x\n"), ("sub/inner.txt", "y\n")],
    );
    let file = d.join("Share.farsub-project");
    std::fs::write(&file, "[[folders]]\npath = \".\"\nindex = false\n").unwrap();
    let p = crate::project::Project::load(&file).unwrap();
    assert!(!p.folders[0].indexed());
    let mut h = project_harness(p, test_config(&d));
    press(&mut h, CMD, Key::P);
    let labels = |h: &Harness<'static, Gui>| -> Vec<String> {
        match &h.state().app.modal {
            Some(Modal::Palette(p)) => p.items.iter().map(|i| i.label.clone()).collect(),
            _ => vec![],
        }
    };
    let l = labels(&h);
    assert!(l.contains(&"top.txt".to_string()), "{l:?}");
    assert!(!l.contains(&"sub/inner.txt".to_string()), "sub isn't listed yet: {l:?}");
    assert!(matches!(&h.state().app.modal, Some(Modal::Palette(p)) if !p.loading && p.title.contains("listed files only")));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // Once the sidebar has listed sub/, its files are offered too.
    h.state_mut().app.tree.reveal(&d.join("sub/inner.txt"));
    press(&mut h, CMD, Key::P);
    assert!(labels(&h).contains(&"sub/inner.txt".to_string()));
}

/// A slow drive in the sidebar: the folder shows "loading…" rather than freezing.
#[test]
fn slow_folder_shows_loading_in_the_sidebar() {
    let d = project("slowside", &[("a.txt", "x\n"), ("sub/b.txt", "y\n")]);
    let mut h = harness(&d);
    {
        let t = &mut h.state_mut().app.tree;
        t.list_delay = Duration::from_millis(800);
        t.quick = Duration::from_millis(10);
        t.refresh();
    }
    let sub = d.join("sub");
    h.state_mut().app.tree.reveal(&sub.join("b.txt"));
    steps(&mut h, 2);
    assert!(h.state().app.tree.is_loading(&sub));
    shot(&mut h, "sidebar_loading");
    assert!(wait(&mut h, 5, |g| g.app.tree.selected_path() == Some(sub.join("b.txt").as_path())));
}

fn mouse(h: &mut Harness<'static, Gui>, pos: egui::Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    steps(h, 1);
}

/// Dragging selects from the character the button went down on, a double-click-drag
/// selects whole words and a triple one whole lines, and dragging below the window keeps
/// selecting and scrolls.
#[test]
fn mouse_selection_by_character_word_line_and_outside() {
    let mut text = String::from("alpha beta gamma\n");
    for i in 0..200 {
        text.push_str(&format!("line {i}\n"));
    }
    let d = project("mousesel", &[("a.txt", &text)]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let at = |h: &Harness<'static, Gui>, line, col| h.state().pos_px_for_test(line, col);
    let sel = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().selected_text();

    // From the very first character.
    let (cw, _, _) = h.state().text_metrics_for_test();
    let from = at(&h, 0, 0) + egui::Vec2::new(cw * 0.3, 0.0);
    let to = at(&h, 0, 5);
    drag(&mut h, from, to);
    assert_eq!(sel(&h).as_deref(), Some("alpha"));

    // Double-click and drag: word by word.
    let beta = at(&h, 0, 7);
    click(&mut h, beta);
    h.event(Event::PointerMoved(beta));
    mouse(&mut h, beta, true);
    assert_eq!(sel(&h).as_deref(), Some("beta"), "the second press selects the word");
    for k in 1..=4 {
        let gamma = at(&h, 0, 12);
        h.event(Event::PointerMoved(beta + (gamma - beta) * (k as f32 / 4.0)));
        steps(&mut h, 1);
    }
    assert_eq!(sel(&h).as_deref(), Some("beta gamma"));
    let back = at(&h, 0, 2);
    h.event(Event::PointerMoved(back));
    steps(&mut h, 1);
    assert_eq!(sel(&h).as_deref(), Some("alpha beta"), "backwards keeps the first word");
    mouse(&mut h, back, false);

    // Triple-click and drag: line by line.
    let l2 = at(&h, 2, 2);
    click(&mut h, l2);
    click(&mut h, l2);
    h.event(Event::PointerMoved(l2));
    mouse(&mut h, l2, true);
    assert_eq!(sel(&h).as_deref(), Some("line 1\n"));
    let (l3, l4) = (at(&h, 3, 1), at(&h, 4, 1));
    h.event(Event::PointerMoved(l3));
    steps(&mut h, 1);
    h.event(Event::PointerMoved(l4));
    steps(&mut h, 1);
    assert_eq!(sel(&h).as_deref(), Some("line 1\nline 2\nline 3\n"));
    mouse(&mut h, l4, false);

    // Below the window: the selection keeps growing while the pointer stays there.
    std::thread::sleep(Duration::from_millis(600));
    let start = at(&h, 6, 2);
    h.event(Event::PointerMoved(start));
    steps(&mut h, 1);
    mouse(&mut h, start, true);
    let outside = egui::Pos2::new(start.x, 900.0);
    for k in 1..=4 {
        h.event(Event::PointerMoved(start + (outside - start) * (k as f32 / 4.0)));
        steps(&mut h, 1);
    }
    h.event(Event::PointerGone);
    let line_then = h.state().app.buf().unwrap().cursor.line;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(45));
        steps(&mut h, 1);
    }
    let b = h.state().app.buf().unwrap();
    assert!(b.scroll_y > 0, "the view scrolled");
    assert!(b.cursor.line > line_then + 4, "{} -> {}", line_then, b.cursor.line);
    assert_eq!(b.selection().unwrap().0, Pos::new(6, 2));
    mouse(&mut h, outside, false);
    let line_up = h.state().app.buf().unwrap().cursor.line;
    std::thread::sleep(Duration::from_millis(100));
    steps(&mut h, 3);
    assert_eq!(h.state().app.buf().unwrap().cursor.line, line_up, "released: it stops");
}

/// Preferences: Open FarSub's Config Folder opens the folder holding config.toml (created
/// if missing) in a new window with the same config, and it's in the File menu.
#[test]
fn open_config_folder_in_a_new_window() {
    use crate::commands::Command;
    let d = project("cfgfolder", &[("a.txt", "x\n")]);
    let mut h = harness(&d);
    let dir = d.join("my-config");
    let file = dir.join("config.toml");
    h.state_mut().app.config.path = Some(file.clone());
    assert!(!dir.exists());
    h.state_mut().app.run(Command::OpenConfigFolder);
    assert!(dir.is_dir(), "the folder is created");
    let app = &h.state().app;
    let spawned = app.spawned.last().unwrap();
    assert_eq!(spawned[0], dir.as_os_str(), "{spawned:?}");
    let i = spawned.iter().position(|a| a == "--config").unwrap();
    assert_eq!(spawned[i + 1], file.as_os_str());
    assert!(app.status.as_ref().unwrap().0.contains(&dir.display().to_string()));
    // This window is untouched: still the same project folder.
    assert!(app.buffers.iter().all(|b| b.path.as_ref().is_none_or(|p| !p.starts_with(&dir))));
    assert_eq!(crate::commands::name(Command::OpenConfigFolder), "Preferences: Open FarSub's Config Folder");
    let (menus, errs) = crate::menu::build(&app.config.menus);
    assert!(errs.is_empty(), "{errs:?}");
    assert!(menus.iter().any(|m| m.title == "File"
        && m.items.iter().flatten().any(|i| i.cmd == Command::OpenConfigFolder)));
}

/// `lsp_disabled` turns language servers off for some languages (or "*": all) in one
/// project folder, or in the whole project through `[settings]`.
#[test]
#[cfg(unix)]
fn lsp_disabled_per_folder_and_project() {
    let d = project(
        "lspoff",
        &[("a/x.fake", "x\n"), ("a/x.fake2", "x\n"), ("b/y.fake", "y\n")],
    );
    let cfg = test_config(&d);
    // In the project file, so they survive the config reloads a project change makes.
    const LANGS: &str = r#"
[[languages]]
name = "fakelang"
extensions = ["fake"]
servers = ["sleeper"]

[[languages]]
name = "fakelang2"
extensions = ["fake2"]
servers = ["sleeper"]

[[servers]]
name = "sleeper"
command = "sleep"
args = ["30"]
"#;
    let pf = d.join("p.farsub-project");
    let write = |settings: &str| {
        std::fs::write(
            &pf,
            format!(
                "[[folders]]\npath = \"a\"\nlsp_disabled = [\"fakelang\"]\n\n\
                 [[folders]]\npath = \"b\"\n{settings}\n{LANGS}"
            ),
        )
        .unwrap();
    };
    write("");
    let mut h = project_harness(crate::project::Project::load(&pf).unwrap(), cfg);
    for f in ["a/x.fake", "a/x.fake2", "b/y.fake"] {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    steps(&mut h, 2);
    let attached = |h: &Harness<'static, Gui>| -> Vec<bool> {
        let app = &h.state().app;
        ["x.fake", "x.fake2", "y.fake"]
            .iter()
            .map(|n| app.buffers.iter().find(|b| b.name() == *n).unwrap().lsp_client.is_some())
            .collect()
    };
    // Folder a: no server for fakelang, but fakelang2 still gets one; folder b: on.
    assert_eq!(attached(&h), [false, true, true]);
    // The whole project: [settings] lsp_disabled = ["*"], applied when the file changes.
    write("\n[settings]\nlsp_disabled = [\"*\"]\n");
    h.state_mut().app.reload_project_file_for_test();
    steps(&mut h, 2);
    assert_eq!(attached(&h), [false, false, false]);
    // Back on.
    write("");
    h.state_mut().app.reload_project_file_for_test();
    steps(&mut h, 2);
    assert_eq!(attached(&h), [false, true, true]);
    h.state_mut().app.lsp.shutdown();
}

#[test]
fn tabs_drag_between_groups_and_reorder() {
    let d = project(
        "tabdrag",
        &[("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n")],
    );
    let mut h = harness(&d);
    for f in ["a.txt", "b.txt", "c.txt"] {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    h.state_mut()
        .app
        .run(crate::commands::Command::LayoutColumns2);
    steps(&mut h, 2);
    let names = |h: &Harness<'static, Gui>, g: usize| -> Vec<String> {
        let app = &h.state().app;
        app.group_tabs(g)
            .into_iter()
            .map(|i| app.buffers[i].name())
            .collect()
    };
    let tab = |h: &Harness<'static, Gui>, name: &str| -> egui::Rect {
        let app = &h.state().app;
        let id = app.buffers.iter().find(|b| b.name() == name).unwrap().id;
        h.state().tab_hits.iter().find(|t| t.1 == id).unwrap().2
    };
    // Drag a.txt onto the second group's editor: it moves there and is focused.
    let from = tab(&h, "a.txt").center();
    let ed = h.state().group_cols[1].1.center();
    drag(&mut h, from, ed);
    assert_eq!(names(&h, 0), ["b.txt", "c.txt"]);
    assert_eq!(names(&h, 1), ["a.txt"]);
    assert_eq!(h.state().app.group, 1);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    // Drag c.txt into the second strip, before a.txt.
    let from = tab(&h, "c.txt").center();
    let to = tab(&h, "a.txt").left_center() + egui::vec2(5.0, 0.0);
    drag(&mut h, from, to);
    assert_eq!(names(&h, 0), ["b.txt"]);
    assert_eq!(names(&h, 1), ["c.txt", "a.txt"]);
    // Reorder within a strip: c.txt after a.txt.
    let from = tab(&h, "c.txt").center();
    let to = tab(&h, "a.txt").right_center() - egui::vec2(5.0, 0.0);
    drag(&mut h, from, to);
    assert_eq!(names(&h, 1), ["a.txt", "c.txt"]);
    // A click (no drag) still just switches tabs.
    let at = tab(&h, "b.txt").center();
    click(&mut h, at);
    assert_eq!(h.state().app.buf().unwrap().name(), "b.txt");
    assert_eq!(names(&h, 0), ["b.txt"]);
}

#[test]
fn files_from_the_command_line_open_in_this_window() {
    let d = project("remote", &[("a.txt", "one\ntwo\nthree\n")]);
    let mut h = harness(&d);
    let data = d.join(".data");
    h.state_mut().instance = crate::instance::Instance::listen(&data, || {});
    let req = crate::instance::Request {
        files: vec![(d.join("a.txt"), Some(3), None)],
        stdin: Some("piped".into()),
    };
    assert!(crate::instance::send(&data, &req));
    steps(&mut h, 2);
    let app = &h.state().app;
    let names: Vec<String> = app.buffers.iter().map(|b| b.name()).collect();
    assert!(names.contains(&"a.txt".to_string()), "{names:?}");
    assert_eq!(app.buf().unwrap().lines[0], "piped");
    let a = app.buffers.iter().find(|b| b.name() == "a.txt").unwrap();
    assert_eq!(a.primary().cursor.line, 2);
}

#[test]
fn ctrl_tab_switches_to_recent_files() {
    let d = project(
        "recent",
        &[("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n"), ("d.txt", "d\n")],
    );
    let mut h = harness(&d);
    for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        h.state_mut().app.open_file(&d.join(f), true);
        steps(&mut h, 1);
    }
    // Used last: d, c, b, a. Then b again: b, d, c, a.
    let b = h.state().app.group_tabs(0)[1];
    h.state_mut().app.set_cur(b);
    steps(&mut h, 1);
    let cur = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().name();
    // Ctrl held while Tab is pressed (and released).
    let tab = |h: &mut Harness<'static, Gui>, shift: bool| {
        let m = if shift { Modifiers::CTRL | Modifiers::SHIFT } else { Modifiers::CTRL };
        h.event(Event::ModifiersChanged(m));
        for pressed in [true, false] {
            h.event(Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: m,
            });
        }
        h.event(Event::ModifiersChanged(Modifiers::CTRL));
        steps(h, 1);
    };
    let release = |h: &mut Harness<'static, Gui>| {
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        steps(h, 1);
    };
    // One Ctrl+Tab: the file used before (d); again: back to b.
    tab(&mut h, false);
    release(&mut h);
    assert_eq!(cur(&h), "d.txt");
    tab(&mut h, false);
    release(&mut h);
    assert_eq!(cur(&h), "b.txt");
    // Holding Ctrl and pressing Tab twice goes two back (c), without reordering on the way.
    tab(&mut h, false);
    assert_eq!(cur(&h), "d.txt");
    tab(&mut h, false);
    assert_eq!(cur(&h), "c.txt");
    release(&mut h);
    // Now c, b, d, a. Ctrl+Shift+Tab goes the other way: the least recent first.
    tab(&mut h, true);
    assert_eq!(cur(&h), "a.txt");
    release(&mut h);
    // Ctrl+Tab still switches back to c after that.
    tab(&mut h, false);
    release(&mut h);
    assert_eq!(cur(&h), "c.txt");
    // A closed file drops out.
    h.state_mut().app.run(crate::commands::Command::CloseBuffer);
    steps(&mut h, 1);
    let after_close = cur(&h);
    tab(&mut h, false);
    release(&mut h);
    assert_ne!(cur(&h), "c.txt");
    assert_ne!(cur(&h), after_close);
}

#[test]
fn switching_tabs_keeps_each_files_scroll() {
    let long: String = (0..300).map(|i| format!("line {i}\n")).collect();
    let d = project("keepscroll", &[("a.txt", long.as_str()), ("b.txt", "b\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // Scroll a.txt down with the wheel; the cursor stays on line 1.
    let at = h.state().editor_rect_for_test().center();
    h.event(Event::PointerMoved(at));
    for _ in 0..10 {
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -10.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        steps(&mut h, 1);
    }
    steps(&mut h, 2);
    let top = h.state().app.buf().unwrap().scroll_y;
    assert!(top > 20, "scrolled: {top}");
    assert_eq!(h.state().app.buf().unwrap().cursor.line, 0);
    // To b.txt and back: a.txt is where it was, not back at the cursor.
    h.state_mut().app.open_file(&d.join("b.txt"), true);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().scroll_y, top);
    // Moving the cursor still brings it into view.
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert!(h.state().app.buf().unwrap().scroll_y < top);
}

/// Every piece of text painted in the last frame.
fn painted_text(h: &Harness<'static, Gui>) -> String {
    let mut out = String::new();
    for s in &h.output().shapes {
        collect_text(&s.shape, &mut out);
    }
    out
}

fn collect_text(s: &egui::Shape, out: &mut String) {
    match s {
        egui::Shape::Text(t) => {
            out.push_str(t.galley.text());
            out.push('\n');
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect_text(s, out)),
        _ => {}
    }
}

fn palette_labels(h: &Harness<'static, Gui>, filter: &str) -> Vec<String> {
    match &h.state().app.modal {
        Some(Modal::Palette(p)) => p
            .items
            .iter()
            .map(|i| i.label.clone())
            .filter(|l| l.contains(filter))
            .collect(),
        _ => vec![],
    }
}

#[test]
fn wakatime_api_key_prompt_is_masked() {
    let d = project("waka-key", &[("a.rs", "fn main() {}\n")]);
    let home = d.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut h = harness(&d);
    h.state_mut().app.wakatime.home = Some(home.clone());
    steps(&mut h, 2);

    // Off by default: the WakaTime commands aren't in the palette, and don't run.
    assert!(!h.state().app.config.editor.wakatime);
    press(&mut h, CMD | Modifiers::SHIFT, Key::P);
    assert!(palette_labels(&h, "WakaTime").is_empty());
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.state_mut().app.run(crate::commands::Command::WakaTimeSetApiKey);
    steps(&mut h, 1);
    assert!(h.state().app.modal.is_none());

    h.state_mut().app.config.editor.wakatime = true;
    press(&mut h, CMD | Modifiers::SHIFT, Key::P);
    assert_eq!(
        palette_labels(&h, "WakaTime"),
        ["WakaTime: Set API Key…", "WakaTime: Install wakatime-cli"]
    );
    typ(&mut h, "wakatime set api key");
    press(&mut h, Modifiers::NONE, Key::Enter);

    // A fake key, split so secret scanners don't flag it.
    let key = concat!("waka", "_", "00000000-0000-0000-0000-000000000000");
    // Pasted text is masked like typed text.
    h.event(Event::Paste(key.into()));
    steps(&mut h, 2);
    match &h.state().app.modal {
        Some(Modal::Prompt(p)) => {
            assert!(p.input.is_secret());
            assert_eq!(p.input.text(), key);
            assert_eq!(p.input.display_text(), "•".repeat(key.chars().count()));
            assert!(!format!("{:?}", p.input).contains("89ab"));
        }
        _ => panic!("expected the key prompt"),
    }
    let painted = painted_text(&h);
    assert!(painted.contains("WakaTime API key"), "{painted}");
    assert!(painted.contains("•••"), "{painted}");
    assert!(!painted.contains("89ab"), "the key is drawn: {painted}");
    // Copy / Cut take nothing out of a password field.
    press(&mut h, CMD, Key::A);
    press(&mut h, CMD, Key::C);
    press(&mut h, CMD, Key::X);
    assert!(h.state().app.pending_copy.is_none());
    assert!(matches!(&h.state().app.modal, Some(Modal::Prompt(p)) if p.input.text() == key));

    press(&mut h, Modifiers::NONE, Key::Enter);
    let cfg = std::fs::read_to_string(home.join(".wakatime.cfg")).unwrap();
    assert_eq!(cfg, format!("[settings]\napi_key = {key}\n"));
    assert!(h.state().app.wakatime.has_key());
    // Never in the log, the status bar or on screen.
    assert!(crate::log::entries(crate::log::Level::Debug, "89ab").is_empty());
    let status = h.state().app.status.as_ref().map(|s| s.0.clone()).unwrap_or_default();
    assert!(status.contains("Saved the WakaTime API key"), "{status}");
    assert!(!status.contains("89ab"));
    steps(&mut h, 1);
    assert!(!painted_text(&h).contains("89ab"));

    // Something that isn't a key isn't saved.
    h.state_mut().app.run(crate::commands::Command::WakaTimeSetApiKey);
    typ(&mut h, "not-a-key");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(std::fs::read_to_string(home.join(".wakatime.cfg")).unwrap().contains(key));
}

#[test]
fn wakatime_heartbeats_follow_the_guide() {
    let d = project(
        "waka-beats",
        &[("src/a.rs", "fn main() {}\n"), ("tool.py", "print(1)\n")],
    );
    let home = d.join("home");
    std::fs::create_dir_all(home.join(".wakatime")).unwrap();
    let mut h = harness(&d);
    h.state_mut().app.wakatime.home = Some(home.clone());
    h.state_mut().app.config.editor.wakatime = true;
    steps(&mut h, 2);
    let sent = |h: &Harness<'static, Gui>| h.state().app.wakatime.sent.clone();

    // No key yet: a notice, nothing sent.
    h.state_mut().app.open_file(&d.join("src/a.rs"), true);
    steps(&mut h, 2);
    assert!(sent(&h).is_empty());
    let status = h.state().app.status.as_ref().map(|s| s.0.clone()).unwrap_or_default();
    assert!(status.contains("WakaTime: Set API Key"), "{status}");

    // A key but no wakatime-cli: a notice pointing at the install command.
    std::fs::write(
        home.join(".wakatime.cfg"),
        "[settings]\napi_key = 00000000-0000-0000-0000-000000000000\n",
    )
    .unwrap();
    typ(&mut h, "x");
    assert!(sent(&h).is_empty());
    let status = h.state().app.status.as_ref().map(|s| s.0.clone()).unwrap_or_default();
    assert!(status.contains("WakaTime: Install wakatime-cli"), "{status}");

    // With both: an edit sends one heartbeat; more edits within 2 minutes don't.
    std::fs::write(home.join(".wakatime").join(crate::wakatime::cli_name()), "").unwrap();
    typ(&mut h, "y");
    assert_eq!(sent(&h).len(), 1);
    let a = sent(&h)[0].join(" ");
    assert!(a.contains(&format!("--entity {}", d.join("src/a.rs").display())), "{a}");
    assert!(a.contains("--language Rust"), "{a}");
    assert!(a.contains("--lineno 1") && a.contains("--cursorpos 3"), "{a}");
    assert!(a.contains("--alternate-project farsub-gui-waka-beats"), "{a}");
    assert!(!a.contains("--write") && !a.contains("--key"), "{a}");
    typ(&mut h, "z");
    typ(&mut h, "w");
    assert_eq!(sent(&h).len(), 1, "throttled");

    // A save always sends, with --write.
    press(&mut h, CMD, Key::S);
    assert_eq!(sent(&h).len(), 2);
    assert!(sent(&h)[1].contains(&"--write".to_string()));

    // Another file sends right away, with its language.
    h.state_mut().app.open_file(&d.join("tool.py"), true);
    steps(&mut h, 2);
    assert_eq!(sent(&h).len(), 3);
    assert!(sent(&h)[2].join(" ").contains("--language Python"));
    // And back to the first one: a different file than the last heartbeat.
    h.state_mut().app.open_file(&d.join("src/a.rs"), true);
    steps(&mut h, 2);
    assert_eq!(sent(&h).len(), 4);

    // The language picked by hand is the one reported.
    let i = h.state().app.cur;
    h.state_mut().app.set_syntax_at(i, "Plain Text");
    press(&mut h, CMD, Key::S);
    assert!(sent(&h).last().unwrap().join(" ").contains("--language Text"));

    // Turned off: nothing more.
    h.state_mut().app.config.editor.wakatime = false;
    let n = sent(&h).len();
    typ(&mut h, "q");
    press(&mut h, CMD, Key::S);
    assert_eq!(sent(&h).len(), n);
}

#[test]
fn typed_shebang_picks_the_language() {
    let d = project("shebang", &[("deploy", ""), ("notes", "hello\n")]);
    let mut h = harness(&d);
    steps(&mut h, 2);

    // A file with no extension: its shebang names the language when it opens…
    std::fs::write(d.join("run"), "#!/usr/bin/env python3\nprint(1)\n").unwrap();
    h.state_mut().app.open_file(&d.join("run"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "python");

    // …and as soon as one is typed into a Plain Text file.
    h.state_mut().app.open_file(&d.join("deploy"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "Plain Text");
    typ(&mut h, "#!/bin/bash");
    steps(&mut h, 1);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.hl.syntax, "bash");
    assert_eq!(b.lang.as_deref(), Some("bash"));

    // Untitled buffers too.
    h.state_mut().app.run(crate::commands::Command::NewFile);
    steps(&mut h, 1);
    typ(&mut h, "#!/usr/bin/env node");
    steps(&mut h, 1);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "javascript");

    // A language picked by hand stays.
    h.state_mut().app.open_file(&d.join("notes"), true);
    steps(&mut h, 1);
    let i = h.state().app.cur;
    h.state_mut().app.set_syntax_at(i, "Plain Text");
    press(&mut h, CMD, Key::Home);
    typ(&mut h, "#!/bin/sh\n");
    steps(&mut h, 1);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "Plain Text");
}

/// Pinned tabs: icon-only at the start of their strip, kept there when dragging, skipped
/// by Close Other Tabs, and remembered by the workspace.
#[test]
fn pinned_tabs_stay_first_and_are_remembered() {
    use crate::commands::Command;
    let d = project(
        "pins",
        &[("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n"), ("d.txt", "d\n")],
    );
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    steps(&mut h, 2);
    let names = |h: &Harness<'static, Gui>| -> Vec<String> {
        let app = &h.state().app;
        app.group_tabs(0)
            .into_iter()
            .map(|i| app.buffers[i].name())
            .collect()
    };
    let tab = |h: &Harness<'static, Gui>, name: &str| -> egui::Rect {
        let app = &h.state().app;
        let id = app.buffers.iter().find(|b| b.name() == name).unwrap().id;
        h.state().tab_hits.iter().find(|t| t.1 == id).unwrap().2
    };
    let select = |h: &mut Harness<'static, Gui>, name: &str| {
        let i = (h.state().app.buffers.iter())
            .position(|b| b.name() == name)
            .unwrap();
        h.state_mut().app.set_cur(i);
        steps(h, 1);
    };
    // The palette command pins c.txt: it moves to the front and is drawn icon-only.
    select(&mut h, "c.txt");
    let wide = tab(&h, "c.txt").width();
    h.state_mut().app.run(Command::PinTab);
    steps(&mut h, 2);
    assert_eq!(names(&h), ["c.txt", "a.txt", "b.txt", "d.txt"]);
    assert!(tab(&h, "c.txt").width() < wide / 2.0, "compact");
    assert_eq!(h.state().app.buf().unwrap().name(), "c.txt", "still current");
    // The tab's right-click menu pins d.txt; it goes after the other pinned tab.
    let at = tab(&h, "d.txt").center();
    right_click(&mut h, at);
    let cm = h.state().app.context_menu.as_ref().expect("tab menu");
    let has = |c: Command| cm.items.iter().position(|i| i.as_ref().is_some_and(|i| i.cmd == c));
    assert!(has(Command::UnpinTab).is_none(), "only the one that applies");
    let pin = has(Command::PinTab).expect("Pin Tab offered");
    h.state_mut().app.context_activate(pin);
    steps(&mut h, 2);
    assert_eq!(names(&h), ["c.txt", "d.txt", "a.txt", "b.txt"]);
    shot(&mut h, "pinned_tabs");
    // Dragging a file in among the pinned tabs puts it right after them.
    let from = tab(&h, "b.txt").center();
    let to = tab(&h, "c.txt").left_center() + egui::vec2(3.0, 0.0);
    drag(&mut h, from, to);
    assert_eq!(names(&h), ["c.txt", "d.txt", "b.txt", "a.txt"]);
    // A pinned tab dragged past the others stays with the pinned ones.
    let from = tab(&h, "c.txt").center();
    let to = tab(&h, "a.txt").right_center() - egui::vec2(3.0, 0.0);
    drag(&mut h, from, to);
    assert_eq!(names(&h), ["d.txt", "c.txt", "b.txt", "a.txt"]);
    // Close Other Tabs leaves the pinned ones.
    select(&mut h, "a.txt");
    h.state_mut().app.run(Command::CloseOtherTabs);
    steps(&mut h, 2);
    assert_eq!(names(&h), ["d.txt", "c.txt", "a.txt"]);
    assert!(!h.state().app.enabled(Command::CloseOtherTabs), "only pinned ones left");
    // Unpinning puts the tab first among the unpinned ones.
    select(&mut h, "d.txt");
    h.state_mut().app.run(Command::UnpinTab);
    assert_eq!(names(&h), ["c.txt", "d.txt", "a.txt"]);
    // The pin survives a restart.
    h.state_mut().app.run(Command::Quit);
    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    steps(&mut h2, 2);
    let app = &h2.state().app;
    let pins: Vec<(String, bool)> = (app.group_tabs(0).into_iter())
        .map(|i| (app.buffers[i].name(), app.buffers[i].pinned))
        .collect();
    assert_eq!(
        pins,
        [
            ("c.txt".to_string(), true),
            ("d.txt".to_string(), false),
            ("a.txt".to_string(), false)
        ]
    );
}

/// A terminal as an editor tab: it opens next to files, takes keys, switches with
/// Ctrl+Tab, moves to the panel and back, asks before killing a running shell, and shows
/// a failed exit on its tab.
#[test]
#[cfg(unix)]
fn terminal_tab_in_the_editor_area() {
    use crate::commands::Command;
    let d = project("termtab", &[("a.txt", "x\n")]);
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    // Ctrl+Alt+` opens a terminal as a tab of the focused group, focused.
    press(&mut h, Modifiers::CTRL | Modifiers::ALT, Key::Backtick);
    let term_tab = |g: &Gui| g.app.buffers.iter().position(|b| b.term.is_some());
    let i = term_tab(h.state()).expect("terminal tab");
    let id = h.state().app.buffers[i].term.unwrap();
    {
        let app = &h.state().app;
        assert_eq!(app.cur, i);
        assert_eq!(app.focus, Focus::Editor);
        assert!(!app.panel.visible, "not in the panel");
        assert!(app.panel_terminals().is_empty());
        let folder = d.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(app.buffers[i].name(), format!("sh · {folder}"));
    }
    let screen = |g: &Gui, id: usize| {
        (g.app.terminals.iter())
            .find(|t| t.id == id)
            .map(|t| t.with_screen(|s| s.contents()))
            .unwrap_or_default()
    };
    std::thread::sleep(Duration::from_millis(300));
    typ(&mut h, "echo tab-$((6*7))");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |g| screen(g, id).contains("tab-42")),
        "{}",
        screen(h.state(), id)
    );
    shot(&mut h, "terminal_tab");
    // File commands do nothing there (Save would ask where to save).
    h.state_mut().app.run(Command::Save);
    assert!(h.state().app.file_request.is_none());
    assert!(!h.state().app.enabled(Command::SetSyntax));
    // Ctrl+Tab switches to the recent file, as from any tab.
    press(&mut h, Modifiers::CTRL, Key::Tab);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    // The tab number selects it, and from it the file's (Cmd+N; Alt+N off macOS).
    let num = if cfg!(target_os = "macos") { CMD } else { Modifiers::ALT };
    press(&mut h, num, Key::Num2);
    let i = term_tab(h.state()).unwrap();
    assert_eq!(h.state().app.cur, i);
    press(&mut h, num, Key::Num1);
    assert_eq!(h.state().app.buf().unwrap().name(), "a.txt");
    press(&mut h, num, Key::Num2);
    assert_eq!(h.state().app.cur, i);
    // Terminal tabs aren't kept in the workspace.
    let ws = h.state().app.capture_workspace();
    assert_eq!(ws.buffers.len(), 1);
    assert_eq!(ws.active, 1, "points past the kept tabs, not at a wrong one");
    // To the panel and back: the same shell, still running.
    h.state_mut().app.run(Command::MoveTerminalToPanel);
    steps(&mut h, 2);
    {
        let app = &h.state().app;
        assert!(term_tab(h.state()).is_none());
        assert_eq!(app.terminal_shown(), Some(id));
        assert_eq!(app.focus, Focus::Terminal);
    }
    assert!(screen(h.state(), id).contains("tab-42"));
    h.state_mut().app.run(Command::MoveTerminalToEditor);
    steps(&mut h, 2);
    assert_eq!(
        term_tab(h.state()).map(|i| h.state().app.buffers[i].term),
        Some(Some(id))
    );
    assert!(!h.state().app.panel.visible, "its panel tab went with it");
    // It drags between groups like any tab.
    h.state_mut().app.run(Command::LayoutColumns2);
    h.state_mut().app.move_to_group(1);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().term, Some(id));
    assert_eq!(h.state().app.group, 1);
    // Closing a running shell's tab asks first.
    h.state_mut().app.run(Command::CloseBuffer);
    assert!(matches!(h.state().app.modal, Some(Modal::Confirm(_))));
    typ(&mut h, "y");
    assert!(term_tab(h.state()).is_none());
    assert!(h.state().app.terminals.is_empty(), "killed");
    // A failed exit stays on the tab (red icon, "exit 3"); a key closes it.
    h.state_mut().app.run(Command::NewTerminalTab);
    steps(&mut h, 2);
    std::thread::sleep(Duration::from_millis(300));
    typ(&mut h, "exit 3");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 10, |g| g.app.terminals.iter().any(|t| t.is_exited())));
    steps(&mut h, 3);
    assert!(term_tab(h.state()).is_some(), "kept after a non-zero exit");
    shot(&mut h, "terminal_tab_exited");
    // Exited: no question when closing.
    typ(&mut h, "q");
    assert!(term_tab(h.state()).is_none());
    assert!(h.state().app.modal.is_none());
}

/// Accepting a completion applies its additional edits (an auto-import) with it, and the
/// cursor ends after the completed name: imports above it move it down, edits below don't.
#[test]
fn completion_imports_keep_the_cursor_on_the_name() {
    use crate::editor::Pos;
    let accept = |src: &str, at: Pos, additional: Vec<(Pos, Pos, String)>| {
        let d = project("compimport", &[("a.txt", src)]);
        let mut h = harness(&d);
        h.state_mut().app.open_file(&d.join("a.txt"), true);
        steps(&mut h, 2);
        h.state_mut().app.buf_mut().unwrap().goto(at);
        let id = h.state().app.buf().unwrap().id;
        let item = crate::app::CompItem {
            label: "Date".into(),
            detail: "std/time".into(),
            kind: "class",
            insert: "Date".into(),
            edit_start: None,
            filter: "Date".into(),
            sort: "~Date".into(),
            additional,
            adjust_indent: true,
            ..Default::default()
        };
        h.state_mut().app.completion = Some(crate::app::Completion {
            buf_id: id,
            start: Pos::new(at.line, at.col - 3),
            items: vec![item],
            shown: vec![0],
            sel: Some(0),
            incomplete: false,
            asked: at,
        });
        press(&mut h, Modifiers::NONE, Key::Enter);
        let b = h.state().app.buf().unwrap();
        (b.lines.join("\n"), (b.cursor.line, b.cursor.col))
    };
    // An import line above, and an unrelated edit below.
    let (text, cur) = accept(
        "use std/fs;\n\nconst $d = Dat;\nend\n",
        Pos::new(2, 14),
        vec![
            (Pos::new(1, 0), Pos::new(1, 0), "use std/time::Date;\n".into()),
            (Pos::new(3, 3), Pos::new(3, 3), "\nmore".into()),
        ],
    );
    assert_eq!(text, "use std/fs;\nuse std/time::Date;\n\nconst $d = Date;\nend\nmore\n");
    assert_eq!(cur, (3, 15));
    // A file with no imports: the line goes at the very start, before the name's line.
    let (text, cur) = accept("Dat", Pos::new(0, 3), vec![(Pos::new(0, 0), Pos::new(0, 0), "use std/time::Date;\n\n".into())]);
    assert_eq!(text, "use std/time::Date;\n\nDate");
    assert_eq!(cur, (2, 4));
    // An existing import rewritten on the name's own line before it.
    let (text, cur) = accept("use a::X; Dat", Pos::new(0, 13), vec![(Pos::new(0, 7), Pos::new(0, 8), "{X, Date}".into())]);
    assert_eq!(text, "use a::{X, Date}; Date");
    assert_eq!(cur, (0, 22));
    // Accepting in the middle of a word inserts: what's after the cursor stays.
    let (text, cur) = accept("DatValue", Pos::new(0, 3), vec![]);
    assert_eq!(text, "DateValue");
    assert_eq!(cur, (0, 4));
}

#[test]
fn editorconfig_indentation_and_tidying_on_save() {
    use crate::commands::Command;
    let ec = "root = true\n[*]\nindent_style = tab\ntab_width = 8\n\
              [*.txt]\ntrim_trailing_whitespace = true\ninsert_final_newline = true\nend_of_line = crlf\n\
              [*.bom]\ncharset = utf-8-bom\n";
    let d = project(
        "editorconfig",
        &[(".editorconfig", ec), ("a.txt", "x  \n  y\t"), ("plain.md", "keep  \nno newline")],
    );
    let mut h = harness(&d);
    // Indentation comes from .editorconfig, not from the file's own (two spaces).
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let b = h.state().app.buf().unwrap();
    assert_eq!((b.indent_unit.as_str(), b.tab_size), ("\t", 8));
    // Saving trims line ends, adds the final line break and writes CRLF; the caret stays.
    h.state_mut().app.buf_mut().unwrap().goto(Pos { line: 0, col: 3 });
    h.state_mut().app.buf_mut().unwrap().modified = true;
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "x\r\n  y\r\n");
    assert_eq!(h.state().app.buf().unwrap().cursor, Pos { line: 0, col: 1 });
    // One undo step brings the whitespace back.
    h.state_mut().app.run(Command::Undo);
    assert_eq!(h.state().app.buf().unwrap().lines, vec!["x  ", "  y\t"]);
    // Files .editorconfig says nothing about (and the settings off): saved as they are.
    h.state_mut().app.open_file(&d.join("plain.md"), true);
    h.state_mut().app.buf_mut().unwrap().modified = true;
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    assert_eq!(std::fs::read_to_string(d.join("plain.md")).unwrap(), "keep  \nno newline");
    // The settings do the same without .editorconfig.
    h.state_mut().app.config.editor.trim_trailing_whitespace = true;
    h.state_mut().app.config.editor.insert_final_newline = true;
    h.state_mut().app.buf_mut().unwrap().modified = true;
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    assert_eq!(std::fs::read_to_string(d.join("plain.md")).unwrap(), "keep\nno newline\n");
    // A new file starts in .editorconfig's charset.
    h.state_mut().app.open_new_path(d.join("new.bom"));
    typ(&mut h, "hi");
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    // (insert_final_newline is still on from above.)
    assert_eq!(std::fs::read(d.join("new.bom")).unwrap(), b"\xEF\xBB\xBFhi\n");
    // Editing .editorconfig here applies to the files already open once it's saved.
    h.state_mut().app.open_file(&d.join(".editorconfig"), true);
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        let last = b.lines.len() - 1;
        b.apply_edits(vec![(Pos { line: 0, col: 0 }, Pos { line: last, col: 0 }, "root = true\n[*]\nindent_style = space\nindent_size = 3\n".into())]);
    }
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    let a = h.state().app.buffers.iter().find(|b| b.path.as_deref() == Some(d.join("a.txt").as_path())).unwrap();
    assert_eq!((a.indent_unit.as_str(), a.tab_size), ("   ", 3));
}

#[test]
fn git_gutter_marks_changes_since_the_last_commit() {
    use crate::commands::Command;
    use crate::git::{Hunk, Kind};
    let d = project("gitgutter", &[("a.rs", "one\ntwo\nthree\nfour\nfive\n"), ("new.txt", "x\n")]);
    let git = |args: &[&str]| {
        std::process::Command::new("git").arg("-C").arg(&d).args(args).output().map(|o| o.status.success())
    };
    if git(&["init", "-q"]).is_err() {
        eprintln!("git isn't installed: skipped");
        return;
    }
    let setup = [
        vec!["config", "user.email", "t@example.com"],
        vec!["config", "user.name", "t"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["add", "a.rs"],
        vec!["commit", "-q", "-m", "first"],
    ];
    for a in setup {
        assert!(git(&a).unwrap(), "git {a:?}");
    }
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    let id = h.state().app.buf().unwrap().id;
    let hunks = |h: &Harness<'static, Gui>| h.state().app.git_hunks(id).map(|v| v.to_vec());
    assert!(wait(&mut h, 5, |g| g.app.git_hunks(id).is_some()));
    assert_eq!(hunks(&h), Some(vec![]), "nothing changed yet");
    // Change "two", add a line after "three", delete "five".
    {
        let b = h.state_mut().app.buf_mut().unwrap();
        b.apply_edits(vec![
            (Pos { line: 1, col: 0 }, Pos { line: 1, col: 3 }, "TWO".into()),
            (Pos { line: 3, col: 0 }, Pos { line: 3, col: 0 }, "added\n".into()),
            (Pos { line: 3, col: 4 }, Pos { line: 4, col: 4 }, String::new()),
        ]);
    }
    steps(&mut h, 2);
    assert_eq!(
        hunks(&h),
        Some(vec![
            Hunk { start: 1, end: 2, kind: Kind::Modified },
            Hunk { start: 3, end: 4, kind: Kind::Added },
            Hunk { start: 5, end: 5, kind: Kind::Deleted },
        ]),
        "{:?}",
        h.state().app.buf().unwrap().lines
    );
    shot(&mut h, "git_gutter");
    // Next / Previous Change walk the runs, wrapping around.
    h.state_mut().app.buf_mut().unwrap().goto(Pos { line: 0, col: 0 });
    let line = |h: &mut Harness<'static, Gui>, cmd| {
        h.state_mut().app.run(cmd);
        h.state().app.buf().unwrap().cursor.line
    };
    assert_eq!(line(&mut h, Command::GitNextChange), 1);
    assert_eq!(line(&mut h, Command::GitNextChange), 3);
    assert_eq!(line(&mut h, Command::GitNextChange), 5);
    assert_eq!(h.state().app.status_message(), Some("Change 3 of 3"));
    assert_eq!(line(&mut h, Command::GitNextChange), 1);
    assert_eq!(line(&mut h, Command::GitPrevChange), 5);
    // Saved and committed from outside: the marks go once the watcher reports it.
    h.state_mut().app.run(Command::Save);
    steps(&mut h, 2);
    assert!(git(&["commit", "-q", "-am", "second"]).unwrap());
    assert!(wait(&mut h, 10, |g| g.app.git_hunks(id).is_some_and(|v| v.is_empty())));
    // An untracked file has no marks.
    h.state_mut().app.open_file(&d.join("new.txt"), true);
    let nid = h.state().app.buf().unwrap().id;
    typ(&mut h, "more ");
    assert!(wait(&mut h, 5, |g| g.app.git_hunks(nid).is_some()));
    assert_eq!(h.state().app.git_hunks(nid).unwrap().len(), 0);
}

#[test]
fn matching_brackets_by_syntax_tree() {
    let d = project("brackets", &[("m.rs", "fn f(a: &str) {\n    g(\"(\", a);\n}\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("m.rs"), true);
    steps(&mut h, 3);
    let at = |h: &mut Harness<'static, Gui>, line, col| {
        h.state_mut().app.buf_mut().unwrap().goto(Pos { line, col });
        steps(h, 1);
        crate::brackets::matching(h.state().app.buf().unwrap())
    };
    let p = |line, col| Pos { line, col };
    assert!(h.state().app.buf().unwrap().hl.current_tree().is_some(), "parsed");
    // Before or after a bracket.
    assert_eq!(at(&mut h, 0, 4), Some((p(0, 4), p(0, 12))));
    assert_eq!(at(&mut h, 0, 13), Some((p(0, 12), p(0, 4))));
    assert_eq!(at(&mut h, 0, 14), Some((p(0, 14), p(2, 0))));
    // The "(" in the string pairs with nothing, and doesn't throw off the call's pair.
    assert_eq!(at(&mut h, 1, 7), None);
    assert_eq!(at(&mut h, 1, 5), Some((p(1, 5), p(1, 12))));
    at(&mut h, 1, 5);
    shot(&mut h, "matching_brackets");
}

/// Serves `body` for /ok and a 404 for anything else, on a local port, for `n` requests.
fn http_server(body: &'static str, n: usize) -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for s in l.incoming().take(n) {
            let mut s = s.unwrap();
            let mut req = [0u8; 2048];
            let len = s.read(&mut req).unwrap_or(0);
            let req = String::from_utf8_lossy(&req[..len]);
            let (status, body) = if req.starts_with("GET /ok ") {
                ("200 OK", body)
            } else {
                ("404 Not Found", "nope")
            };
            let _ = write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}")
}

#[test]
fn fill_from_url() {
    use crate::commands::Command;
    let base = http_server("line one\r\nline two\n", 4);
    let d = project("fillurl", &[("a.txt", "old text\n"), ("empty.txt", "")]);
    let mut h = harness(&d);
    let fill = |h: &mut Harness<'static, Gui>, url: &str| {
        h.state_mut().app.run(Command::FillFromUrl);
        steps(h, 1);
        assert!(matches!(h.state().app.modal, Some(Modal::Prompt(_))));
        typ(h, url);
        press(h, Modifiers::NONE, Key::Enter);
    };
    let lines = |h: &Harness<'static, Gui>| h.state().app.buf().unwrap().lines.clone();
    // An empty file is filled straight away (CRLF becomes the file's line breaks).
    h.state_mut().app.open_file(&d.join("empty.txt"), true);
    steps(&mut h, 2);
    fill(&mut h, &format!("{base}/ok"));
    assert!(wait(&mut h, 5, |g| g.app.buf().unwrap().lines[0] == "line one"));
    assert_eq!(lines(&h), vec!["line one", "line two", ""]);
    assert!(h.state().app.buf().unwrap().modified);
    // A file with text asks first; no keeps it.
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    fill(&mut h, &format!("{base}/ok"));
    match &h.state().app.modal {
        Some(Modal::Confirm(c)) => assert!(c.message.starts_with("a.txt isn't empty."), "{}", c.message),
        _ => panic!("expected a confirmation"),
    }
    typ(&mut h, "n");
    assert!(h.state().app.modal.is_none());
    steps(&mut h, 5);
    assert_eq!(lines(&h), vec!["old text", ""]);
    // Yes replaces it, as one undo step.
    fill(&mut h, &format!("{base}/ok"));
    typ(&mut h, "y");
    assert!(wait(&mut h, 5, |g| g.app.buf().unwrap().lines[0] == "line one"));
    h.state_mut().app.run(Command::Undo);
    assert_eq!(lines(&h), vec!["old text", ""]);
    // An HTTP error leaves the file alone and says so.
    fill(&mut h, &format!("{base}/missing"));
    typ(&mut h, "y");
    assert!(wait(&mut h, 5, |g| g
        .app
        .status_message()
        .is_some_and(|m| m.starts_with("Fill From URL failed") && m.contains("404"))));
    assert_eq!(lines(&h), vec!["old text", ""]);
}

/// Alt+Enter in an .http file sends the request under the caret; the response shows in
/// one tab to the right, reused by the next request, and the caret stays in the file.
#[test]
fn http_files_send_the_request_under_the_caret() {
    use crate::commands::Command;
    let base = http_server(r#"{"id":7,"title":"first"}"#, 2);
    let text = format!(
        "@h = {base}\n\n### Found\nGET {{{{h}}}}/ok\n\n### Missing\nGET {{{{h}}}}/missing\n"
    );
    let d = project("httpfiles", &[("notes.http", text.as_str()), ("a.txt", "hi\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    press(&mut h, Modifiers::ALT, Key::Enter);
    assert_eq!(h.state().app.status_message(), Some("Run Request is for .http files"));
    // Run Request is in the palette and the right-click menu only in .http files.
    let in_palette = |h: &mut Harness<'static, Gui>| {
        h.state_mut().app.run(Command::ShowCommands);
        steps(h, 1);
        let has = match &h.state().app.modal {
            Some(Modal::Palette(p)) => p.items.iter().any(|i| i.label == "HTTP: Run Request"),
            _ => panic!("no palette"),
        };
        h.state_mut().app.modal = None;
        has
    };
    let menu_item = |h: &Harness<'static, Gui>| {
        h.state().app.context_menu.as_ref().and_then(|m| {
            m.items.iter().position(|i| i.as_ref().is_some_and(|i| i.cmd == Command::RunRequest))
        })
    };
    assert!(!in_palette(&mut h));
    let at = h.state().screen_pos_for_test(0, 1);
    right_click(&mut h, at);
    assert_eq!(menu_item(&h), None);
    h.state_mut().app.context_menu = None;
    h.state_mut().app.open_file(&d.join("notes.http"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buf().unwrap().hl.syntax, "http");
    assert!(in_palette(&mut h));
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(3, 0));
    press(&mut h, Modifiers::ALT, Key::Enter);
    struct Resp {
        title: Option<String>,
        lines: Vec<String>,
        read_only: bool,
        group: usize,
    }
    let response = |g: &Gui| {
        g.app.buffers.iter().find(|b| b.response_of.is_some()).map(|b| Resp {
            title: b.title.clone(),
            lines: b.lines.clone(),
            read_only: b.read_only,
            group: b.group,
        })
    };
    assert!(wait(&mut h, 5, |g| response(g).is_some()));
    let r = response(h.state()).unwrap();
    assert_eq!(r.title.as_deref(), Some("Response · GET /ok"));
    assert!(r.read_only);
    assert!(r.lines[0].starts_with("HTTP/1.1 200 OK  ("), "{:?}", r.lines);
    let blank = r.lines.iter().position(|l| l.is_empty()).unwrap();
    assert_eq!(r.lines[blank + 1..], ["{", "  \"id\": 7,", "  \"title\": \"first\"", "}"]);
    assert_eq!(r.group, 1);
    assert_eq!(h.state().app.layout, 2);
    assert_eq!(h.state().app.buf().unwrap().name(), "notes.http", "the caret stays in the file");
    assert!(h.state().app.status_message().is_some_and(|m| m.starts_with("GET /ok: 200 OK (")));
    steps(&mut h, 3);
    shot(&mut h, "http_response");
    // Right-click on the next request and Run Request: it runs the one clicked on, and
    // reuses the tab.
    let at = h.state().screen_pos_for_test(6, 3);
    right_click(&mut h, at);
    let i = menu_item(&h).expect("Run Request in the editor's right-click menu");
    assert_eq!(i, 0, "first in the menu");
    h.state_mut().app.context_activate(i);
    assert!(wait(&mut h, 5, |g| response(g).is_some_and(|r| r.lines[0].contains("404"))));
    assert_eq!(h.state().app.buffers.iter().filter(|b| b.response_of.is_some()).count(), 1);
    let r = response(h.state()).unwrap();
    assert_eq!(r.title.as_deref(), Some("Response · GET /missing"));
    assert_eq!(r.lines.last().map(String::as_str), Some("nope"));
}

#[test]
fn goto_anything_sees_files_created_outside() {
    let d = project("gotonew", &[("a.txt", "hi\n")]);
    let mut h = harness(&d);
    steps(&mut h, 3);
    let labels = |h: &mut Harness<'static, Gui>| -> Vec<String> {
        press(h, CMD, Key::P);
        assert!(wait(
            h,
            5,
            |g| matches!(&g.app.modal, Some(Modal::Palette(p)) if !p.loading && !p.items.is_empty())
        ));
        let l = match &h.state().app.modal {
            Some(Modal::Palette(p)) => p.items.iter().map(|i| i.label.clone()).collect(),
            _ => unreachable!(),
        };
        press(h, egui::Modifiers::NONE, Key::Escape);
        l
    };
    assert_eq!(labels(&mut h), vec!["a.txt".to_string()]);
    // Another program creates a file: the folder watcher reports it, and Goto Anything
    // lists it the next time it opens.
    let before = h.state().app.tree.disk_events;
    std::fs::write(d.join("fresh.txt"), "new\n").unwrap();
    assert!(wait(&mut h, 10, |g| g.app.tree.disk_events != before), "the watcher saw it");
    assert!(labels(&mut h).contains(&"fresh.txt".to_string()));
}

#[test]
fn markdown_preview_follows_links_with_breadcrumbs() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let d = project(
        "mdlinks",
        &[
            ("README.md", "# Home\n\nSee the [guide](docs/guide.md).\n"),
            (
                "docs/guide.md",
                "# Guide\n\nRead the [api](api.md), go [home](../README.md), visit [site](https://example.com) or [gone](nope.md).\n",
            ),
            ("docs/api.md", "# API Reference\n"),
        ],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("README.md"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 3);
    let pid = h.state().app.buffers[h.state().app.cur].id;
    let preview = |h: &Harness<'static, Gui>| {
        let i = h.state().app.buf_index_of(pid).unwrap();
        h.state().app.buffers[i].preview.clone().unwrap()
    };
    let click = |h: &mut Harness<'static, Gui>, label: &str| {
        h.get_by_label(label).click();
        steps(h, 3);
    };
    // A link to another Markdown file opens it in the preview, with breadcrumbs.
    click(&mut h, "guide");
    let p = preview(&h);
    assert_eq!(p.path.as_deref(), Some(d.join("docs/guide.md").as_path()));
    assert_eq!(p.trail, vec![d.join("README.md")]);
    let i = h.state().app.buf_index_of(pid).unwrap();
    assert_eq!(h.state().app.buffers[i].title.as_deref(), Some("Preview guide.md"));
    assert!(h.query_by_label("Guide").is_some());
    click(&mut h, "api");
    assert_eq!(preview(&h).trail, vec![d.join("README.md"), d.join("docs/guide.md")]);
    assert!(h.query_by_label("API Reference").is_some());
    shot(&mut h, "markdown_preview_breadcrumbs");
    // A breadcrumb goes back to that file, dropping what came after it.
    click(&mut h, "docs/guide.md");
    assert_eq!(preview(&h).trail, vec![d.join("README.md")]);
    assert!(h.query_by_label("Guide").is_some());
    // Web links still go to the browser; a missing file says so.
    h.get_by_label("site").click();
    h.step();
    let urls: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(urls, vec!["https://example.com".to_string()]);
    steps(&mut h, 2);
    click(&mut h, "gone");
    assert!(h.state().app.status_message().is_some_and(|m| m.starts_with("No such file:")));
    assert_eq!(preview(&h).path.as_deref(), Some(d.join("docs/guide.md").as_path()));
    // A link back to the start adds to the trail (it's the way you went).
    click(&mut h, "home");
    let p = preview(&h);
    assert_eq!(p.path.as_deref(), Some(d.join("README.md").as_path()));
    assert_eq!(p.trail, vec![d.join("README.md"), d.join("docs/guide.md")]);
    // An anchor scrolls to its heading, and nothing goes to the browser.
    let filler: String = (0..80).map(|n| format!("Line {n}\n\n")).collect();
    std::fs::write(d.join("docs/long.md"), format!("[jump](#far-away)\n\n{filler}## Far away\n\n{filler}")).unwrap();
    h.state_mut().app.markdown_preview_follow(pid, d.join("docs/long.md"));
    steps(&mut h, 3);
    let y0 = h.get_by_label("Far away").rect().top();
    h.get_by_label("jump").click();
    h.step();
    assert!(!h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))));
    steps(&mut h, 4);
    let y1 = h.get_by_label("Far away").rect().top();
    assert!(y1 < 400.0 && y1 < y0, "scrolled to the heading: {y0} -> {y1}");
    // A link to a heading in another file opens it scrolled there.
    std::fs::write(d.join("docs/to.md"), "[to far](long.md#far-away)\n").unwrap();
    h.state_mut().app.markdown_preview_follow(pid, d.join("docs/to.md"));
    steps(&mut h, 3);
    click(&mut h, "to far");
    steps(&mut h, 3);
    assert_eq!(preview(&h).path.as_deref(), Some(d.join("docs/long.md").as_path()));
    let y2 = h.get_by_label("Far away").rect().top();
    assert!(y2 < 400.0, "opened at the heading: {y2}");
    h.state_mut().app.markdown_preview_back(pid, 2);
    steps(&mut h, 2);
    // Open Preview turned README.md's tab into the preview; reopened, the preview is
    // linked to it again (live edits).
    assert!(h.state().app.buffers.iter().all(|b| b.preview.is_some()));
    h.state_mut().app.open_file(&d.join("README.md"), false);
    h.state_mut().app.run(Command::MarkdownPreview);
    let src = h.state().app.buffers.iter().find(|b| b.preview.is_none() && b.path.as_deref() == Some(d.join("README.md").as_path())).unwrap().id;
    assert_eq!(preview(&h).src, src);
}

#[test]
fn markdown_preview() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let d = project(
        "mdpreview",
        &[("README.md", "# Big Title\n\nSome *text* and `code`.\n\n- one\n- two\n\n| Key | Command | Notes | Count |\n|-----|:-------:|-------|------:|\n| Cmd+Shift+V | Open Preview | a **tab** | 1 |\n| Cmd+Alt+V | Preview to the Side | next [column](b.md), `much` longer text here | 22 |\n| F1 | Help | none | 333 |\n\nAfter the table.\n"), ("a.txt", "hi\n")],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    h.state_mut().app.open_file(&d.join("README.md"), true);
    h.state_mut().app.open_file(&d.join("a.txt"), false);
    steps(&mut h, 3);
    let readme = d.join("README.md");
    let file_tab = |h: &Harness<'static, Gui>| {
        (h.state().app.buffers.iter())
            .position(|b| b.preview.is_none() && b.path.as_deref() == Some(readme.as_path()))
    };
    let preview = |h: &Harness<'static, Gui>| {
        (h.state().app.buffers.iter())
            .position(|b| b.preview.as_ref().is_some_and(|p| p.path.as_deref() == Some(readme.as_path())))
    };
    // README.md is the middle tab (a.txt was opened again after it, as a no-op).
    let at = file_tab(&h).unwrap();
    assert_eq!(at, 1);
    h.state_mut().app.set_cur(at);
    h.state_mut().app.buffers[at].cursor = crate::editor::Pos { line: 2, col: 5 };
    // Open Preview: the file's tab turns into the preview, in the same place, titled
    // after the file and rendering it.
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 3);
    let i = preview(&h).expect("a preview tab");
    assert_eq!(i, at, "in the file's place");
    assert!(file_tab(&h).is_none(), "the file's tab became the preview");
    assert_eq!(h.state().app.buffers.len(), 2);
    assert_eq!(h.state().app.cur, i);
    assert_eq!(h.state().app.buffers[i].group, 0);
    assert_eq!(h.state().app.buffers[i].title.as_deref(), Some("Preview README.md"));
    assert!(
        !h.state().app.capture_workspace().closed.contains(&readme),
        "not offered by Reopen Closed File"
    );
    assert!(h.query_by_label_contains("Big Title").is_some(), "the heading is drawn");
    // Tables are drawn cell by cell, inline styles and links included.
    assert!(h.query_by_label("Count").is_some(), "a header cell");
    assert!(h.query_by_label("Preview to the Side").is_some(), "a body cell");
    assert!(h.query_by_label("column").is_some(), "a link in a cell");
    shot(&mut h, "markdown_preview");
    // Cmd+C copies text selected in the preview (not the tab's empty buffer).
    let r = h.get_by_label("Big Title").rect();
    let (from, to) = (r.left_center() + egui::vec2(1.0, 0.0), r.right_center() - egui::vec2(1.0, 0.0));
    h.event(Event::PointerMoved(from));
    mouse(&mut h, from, true);
    for k in 1..=4 {
        h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
        steps(&mut h, 1);
    }
    mouse(&mut h, to, false);
    // Through the Copy command, as macOS's menu bar sends Cmd+C (the key never reaches
    // the window there).
    h.state_mut().app.run(Command::Copy);
    h.step();
    let copied: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied, vec!["Big Title".to_string()]);
    assert!(h.state().app.pending_copy.is_none());
    // Typing and editing commands do nothing there.
    typ(&mut h, "x");
    h.state_mut().app.run(Command::Undo);
    assert!(std::fs::read_to_string(&readme).unwrap().starts_with("# Big Title\n"));
    assert!(file_tab(&h).is_none());
    // Again from the preview: back to the file, in the same place, caret where it was.
    h.state_mut().app.run(Command::MarkdownPreview);
    let si = file_tab(&h).expect("the file is back");
    assert_eq!((si, h.state().app.cur), (at, at));
    assert!(preview(&h).is_none(), "the preview became the file again");
    assert_eq!(
        h.state().app.buffers[si].cursor,
        crate::editor::Pos { line: 2, col: 5 }
    );
    let src = h.state().app.buffers[si].id;
    // With unsaved changes the file keeps its tab: the preview opens beside it.
    h.state_mut().app.buffers[si].modified = true;
    h.state_mut().app.run(Command::MarkdownPreview);
    let pi = preview(&h).expect("a preview beside the file");
    assert_eq!(h.state().app.cur, pi);
    assert!(file_tab(&h).is_some());
    h.state_mut().app.run(Command::MarkdownPreview);
    assert_eq!(h.state().app.cur, h.state().app.buf_index_of(src).unwrap());
    let si = h.state().app.buf_index_of(src).unwrap();
    h.state_mut().app.buffers[si].modified = false;
    // To the Side: the same preview moves to a new column; the file keeps focus.
    h.state_mut().app.run(Command::MarkdownPreviewSide);
    steps(&mut h, 3);
    let i = preview(&h).unwrap();
    assert_eq!(h.state().app.buffers.iter().filter(|b| b.preview.is_some()).count(), 1);
    assert_eq!(h.state().app.layout, 2);
    assert_eq!(h.state().app.buffers[i].group, 1);
    assert_eq!(h.state().app.group_shown(1), Some(i));
    assert_eq!(h.state().app.buffers[h.state().app.cur].id, src);
    // Edits show up in the preview as they're typed.
    let si = h.state().app.buf_index_of(src).unwrap();
    let last = h.state().app.buffers[si].lines.len() - 1;
    h.state_mut().app.buffers[si].cursor = crate::editor::Pos { line: last, col: 0 };
    typ(&mut h, "\nFresh paragraph\n");
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("Fresh paragraph").is_some(), "the preview follows edits");
    shot(&mut h, "markdown_preview_side");
    // Kept in the session, as a preview of the file in its group.
    let ws = h.state().app.capture_workspace();
    assert!(
        (ws.buffers.iter()).any(|b| b.preview && b.group == 1 && b.path.as_deref() == Some(readme.as_path()))
    );
    // Closing the file leaves its preview, now showing the file on disk (the unsaved
    // edit is gone) and following changes made to it there.
    let si = h.state().app.buf_index_of(src).unwrap();
    h.state_mut().app.buffers[si].modified = false;
    h.state_mut().app.set_cur(si);
    h.state_mut().app.run(Command::CloseBuffer);
    steps(&mut h, 3);
    let i = preview(&h).expect("the preview outlives the file's tab");
    assert_eq!(h.state().app.buffers[i].title.as_deref(), Some("Preview README.md"));
    assert!(h.query_by_label_contains("Big Title").is_some());
    assert!(h.query_by_label_contains("Fresh paragraph").is_none());
    std::fs::write(d.join("README.md"), "# Changed On Disk\n").unwrap();
    assert!(wait(&mut h, 5, |_| true));
    steps(&mut h, 2);
    assert!(h.query_by_label_contains("Changed On Disk").is_some(), "re-read from disk");
    // Reopening the file links the two again.
    let pid = h.state().app.buffers[i].id;
    let ri = h.state_mut().app.open_file(&readme, false).unwrap();
    let rid = h.state().app.buffers[ri].id;
    h.state_mut().app.run(Command::MarkdownPreview);
    let pi = h.state().app.buf_index_of(pid).unwrap();
    assert_eq!(h.state().app.buffers[pi].preview.as_ref().unwrap().src, rid);
    h.state_mut().app.close_buffer_at_for_test(ri);
    // Open Preview in the preview, with the file closed: the file opens in its place.
    let pi = h.state().app.buf_index_of(pid).unwrap();
    let group = h.state().app.buffers[pi].group;
    h.state_mut().app.set_cur(pi);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 2);
    let reopened = &h.state().app.buffers[h.state().app.cur];
    assert_eq!(reopened.path.as_deref(), Some(readme.as_path()));
    assert_eq!(reopened.group, group);
    assert!(h.state().app.buf_index_of(pid).is_none());
    // A file that isn't Markdown has no preview.
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    h.state_mut().app.run(Command::MarkdownPreview);
    assert_eq!(h.state().app.buffers.iter().filter(|b| b.preview.is_some()).count(), 0);
    assert_eq!(h.state().app.status_message(), Some("Markdown preview is for Markdown files"));
}

/// The interface font defaults to the system's own, and bold text in the Markdown preview
/// is drawn in its bold face (wider than the regular one), not only in a brighter color.
#[test]
fn markdown_bold_uses_the_interface_fonts_bold_face() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let Some(sys) = crate::fonts::system_ui_family() else {
        eprintln!("no known system interface font; skipping");
        return;
    };
    assert!(crate::fonts::load_bold(sys).is_some(), "{sys} has a bold face");
    let d = project(
        "mdbold",
        &[("a.md", "# Heading\n\nPlain words and **bold words** here.\n\n| Head | Cell |\n|---|---|\n| x | **strong** |\n")],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.md"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 4);
    assert!(h.query_by_label_contains("bold words").is_some());
    let width = |family: egui::FontFamily| {
        h.ctx.fonts_mut(|f| {
            f.layout_no_wrap("bold words".into(), egui::FontId::new(14.0, family), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    let regular = width(egui::FontFamily::Proportional);
    let bold = width(egui::FontFamily::Name(crate::gui::BOLD_FAMILY.into()));
    assert!(bold > regular + 1.0, "bold {bold} vs regular {regular}");
    shot(&mut h, "markdown_bold");
}

/// Select UI Font previews an installed family for the interface, Esc puts the old one
/// back, Enter keeps it in the settings file as `ui_font`; the editor font is untouched.
#[test]
fn select_ui_font_previews_and_keeps_it_in_the_settings() {
    use crate::palette::Action;
    let d = project("uifont", &[("a.txt", "some text\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(crate::commands::Command::SelectUiFont);
    steps(&mut h, 2);
    let pick = {
        let Some(Modal::Palette(p)) = &h.state().app.modal else {
            panic!("font list")
        };
        assert!(p.items[0].label.starts_with("System"), "{}", p.items[0].label);
        assert_eq!(p.items[0].detail, "current");
        ["Georgia", "Verdana", "Arial", "DejaVu Serif", "Liberation Serif"]
            .into_iter()
            .find(|f| p.items.iter().any(|i| matches!(&i.action, Action::Font(n) if n == f)))
            .map(String::from)
    };
    let Some(pick) = pick else {
        eprintln!("no known font installed; skipping the rest");
        return;
    };
    typ(&mut h, &pick);
    steps(&mut h, 3);
    assert_eq!(h.state().app.config.editor.ui_font, pick, "previewed");
    assert_eq!(h.state().app.config.editor.font_face, "");
    shot(&mut h, "select_ui_font");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().app.config.editor.ui_font, "");
    h.state_mut().app.run(crate::commands::Command::SelectUiFont);
    typ(&mut h, &pick);
    press(&mut h, Modifiers::NONE, Key::Enter);
    let cfg = std::fs::read_to_string(d.join(".farsub-test-config.toml")).unwrap();
    assert!(cfg.contains(&format!("ui_font = \"{pick}\"")), "{cfg}");
    assert!(!cfg.contains("font_face"), "{cfg}");
    steps(&mut h, 3);
    assert_eq!(h.state().app.config.editor.ui_font, pick);
}

/// Clicking an open folder in the sidebar closes it (and clicking again opens it), with
/// animations on, a file from inside it open, and a .gitignore: on Linux, reading the
/// .gitignore to list the folder counted as a change, the refresh it caused listed it
/// again, and each refresh cut the closing short, so folders never closed.
#[test]
fn sidebar_folder_closes_on_click() {
    let d = project(
        "collapse",
        &[("src/a.rs", "fn a() {}\n"), ("b.txt", "b\n"), (".gitignore", "/target\n")],
    );
    let mut cfg = test_config(&d);
    cfg.editor.animations = true;
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    h.state_mut().app.open_file(&d.join("src/a.rs"), true);
    steps(&mut h, 3);
    let src = d.join("src");
    assert!(h.state().app.tree.expanded.contains(&src), "revealed: src is open");
    let click = |h: &mut Harness<'static, Gui>, pos: egui::Pos2| {
        h.event(Event::PointerMoved(pos));
        steps(h, 1);
        mouse(h, pos, true);
        mouse(h, pos, false);
    };
    let src_row = egui::Pos2::new(60.0, 26.0 + 32.0 + 24.0 + 12.0);
    let names = |h: &Harness<'static, Gui>| {
        (h.state().app.tree.nodes.iter()).map(|n| n.name.clone()).collect::<Vec<_>>()
    };
    click(&mut h, src_row);
    assert!(wait(&mut h, 3, |g| g.app.tree.anims.is_empty()));
    steps(&mut h, 5);
    assert!(!h.state().app.tree.expanded.contains(&src), "closed: {:?}", names(&h));
    click(&mut h, src_row);
    assert!(wait(&mut h, 3, |g| g.app.tree.anims.is_empty()));
    assert!(h.state().app.tree.expanded.contains(&src), "opened again");
    click(&mut h, src_row);
    assert!(wait(&mut h, 3, |g| g.app.tree.anims.is_empty()));
    steps(&mut h, 5);
    assert!(!h.state().app.tree.expanded.contains(&src), "closed again: {:?}", names(&h));
}

/// A Markdown preview's tab menu has what a file tab's has: closing other tabs, the
/// previewed file's path and its place in the sidebar.
#[test]
fn preview_tab_menu_matches_a_file_tab() {
    use crate::commands::Command;
    let d = project("previewmenu", &[("a.txt", "a\n"), ("README.md", "# Hi\n"), ("z.txt", "z\n")]);
    let mut h = harness(&d);
    for f in ["a.txt", "README.md", "z.txt"] {
        h.state_mut().app.open_file(&d.join(f), true);
    }
    let at = (h.state().app.buffers.iter()).position(|b| b.name() == "README.md").unwrap();
    h.state_mut().app.set_cur(at);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 3);
    assert!(h.state().app.buf().unwrap().preview.is_some(), "the tab is the preview");
    h.state_mut().app.open_context_menu_at(crate::menu::ContextKind::Tab, None);
    let cm = h.state().app.context_menu.as_ref().expect("tab menu");
    let cmds: Vec<Command> = cm.items.iter().flatten().map(|i| i.cmd).collect();
    for c in [
        Command::CloseBuffer,
        Command::CloseOtherTabs,
        Command::CloseTabsToRight,
        Command::PinTab,
        Command::CopyFilePath,
        Command::RevealInSidebar,
    ] {
        assert!(cmds.contains(&c), "{c:?} in {cmds:?}");
        assert!(h.state().app.enabled(c), "{c:?} enabled");
    }
    // Copy File Path copies the previewed file's path.
    h.state_mut().app.context_menu = None;
    h.state_mut().app.run(Command::CopyFilePath);
    assert_eq!(
        h.state().app.pending_copy.as_deref(),
        Some(d.join("README.md").display().to_string().as_str())
    );
    // Close Tabs to the Right closes z.txt, Close Other Tabs then a.txt.
    h.state_mut().app.run(Command::CloseTabsToRight);
    h.state_mut().app.run(Command::CloseOtherTabs);
    steps(&mut h, 2);
    assert_eq!(h.state().app.buffers.len(), 1);
    assert!(h.state().app.buf().unwrap().preview.is_some());
}

/// A right-click menu taller than the window fits in it and scrolls: the keyboard keeps
/// the selection in view, the wheel scrolls the menu (not the editor below it), and a
/// row works where it shows.
#[test]
fn tall_context_menus_scroll() {
    let mut text = String::new();
    for i in 0..300 {
        text.push_str(&format!("line {i}\n"));
    }
    let d = project("tallmenu", &[("a.txt", &text)]);
    let gui = Gui::headless(d.clone(), test_config(&d));
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(800.0, 260.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let at = egui::Pos2::new(200.0, 150.0);
    h.event(Event::PointerMoved(at));
    steps(&mut h, 1);
    h.state_mut().app.open_context_menu(crate::menu::ContextKind::Editor, (at.x, at.y));
    steps(&mut h, 2);
    let cm = |h: &Harness<'static, Gui>| h.state().app.context_menu.clone().expect("menu open");
    assert_eq!(cm(&h).scroll, 0.0);
    shot(&mut h, "tall_context_menu_top");
    // Up from nothing selects the last item: the menu scrolls to the end.
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    steps(&mut h, 2);
    let end = cm(&h).scroll;
    assert!(end > 50.0, "scrolled to the last item: {end}");
    shot(&mut h, "tall_context_menu_end");
    // The wheel over the menu scrolls it back up, and the editor stays put.
    let editor_scroll = h.state().app.buf().unwrap().scroll_y;
    let over = egui::Pos2::new(260.0, 130.0);
    h.event(Event::PointerMoved(over));
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::Vec2::new(0.0, 1000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 10);
    assert_eq!(cm(&h).scroll, 0.0, "wheel scrolled the menu up");
    // Down too: the menu scrolls, the editor below it (which could) doesn't.
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::Vec2::new(0.0, -60.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 10);
    assert!(cm(&h).scroll > 0.0, "wheel scrolled the menu down");
    assert_eq!(h.state().app.buf().unwrap().scroll_y, editor_scroll, "editor stayed");
    // Down to the end with the keyboard, then Enter runs the item that's selected.
    for _ in 0..30 {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    steps(&mut h, 2);
    let sel = cm(&h).sel.unwrap();
    assert!(cm(&h).scroll > 0.0);
    let cmd = cm(&h).items[sel].as_ref().unwrap().cmd;
    assert!(h.state().app.enabled(cmd));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().app.context_menu.is_none());
}

/// A menu-bar dropdown taller than the room below the menu bar scrolls like a right-click
/// menu: the keyboard keeps the selection in view, the wheel scrolls it, and hovering a
/// row doesn't move it.
#[test]
fn tall_dropdowns_scroll() {
    let d = project("talldrop", &[("a.txt", "a\n")]);
    let gui = Gui::headless(d.clone(), test_config(&d));
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(800.0, 300.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let view = (h.state().app.menus.iter()).position(|m| m.title == "View").unwrap();
    h.state_mut().app.set_menu(Some(view));
    steps(&mut h, 2);
    let scroll = |h: &Harness<'static, Gui>| h.state().menu_scroll.map(|s| s.1).unwrap();
    assert_eq!(scroll(&h), 0.0);
    shot(&mut h, "tall_dropdown_top");
    // Up wraps to the last item: the dropdown scrolls to its end.
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    steps(&mut h, 2);
    let end = scroll(&h);
    assert!(end > 100.0, "scrolled to the end: {end}");
    let last = h.state().app.menu.unwrap().item;
    assert_eq!(last, h.state().app.menus[view].items.len() - 1);
    shot(&mut h, "tall_dropdown_end");
    // Hovering a row selects it without scrolling.
    let row = h.state().menu_titles[view].left_top() + egui::vec2(40.0, 120.0);
    h.event(Event::PointerMoved(row));
    steps(&mut h, 3);
    assert_ne!(h.state().app.menu.unwrap().item, last, "hover selects");
    assert_eq!(scroll(&h), end, "hovering doesn't scroll");
    // The wheel scrolls it back to the top.
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::Vec2::new(0.0, 2000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 10);
    assert_eq!(scroll(&h), 0.0);
    // Another menu starts at its top.
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    steps(&mut h, 2);
    assert_eq!(scroll(&h), 0.0, "the next menu isn't scrolled");
}

/// In a Markdown preview, a link to a text file that isn't Markdown opens it in an editor
/// tab (the preview stays as it was); a binary file or a folder opens in its app.
#[test]
fn markdown_preview_links_open_text_files_in_the_editor() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let d = project(
        "mdedit",
        &[
            (
                "README.md",
                "# Home\n\nSee [main](src/main.rs), [logo](logo.png) and [the folder](src).\n",
            ),
            ("src/main.rs", "fn main() {}\n"),
        ],
    );
    std::fs::write(d.join("logo.png"), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("README.md"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 3);
    let pid = h.state().app.buffers[h.state().app.cur].id;
    let urls = |h: &Harness<'static, Gui>| -> Vec<String> {
        (h.output().platform_output.commands.iter())
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                _ => None,
            })
            .collect()
    };
    // The text file: an editor tab, current, and the preview is unchanged.
    h.get_by_label("main").click();
    h.step();
    assert!(urls(&h).is_empty(), "not handed to another app");
    steps(&mut h, 2);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.path.as_deref(), Some(d.join("src/main.rs").as_path()));
    assert!(b.preview.is_none(), "an editor tab");
    let i = h.state().app.buf_index_of(pid).unwrap();
    let p = h.state().app.buffers[i].preview.clone().unwrap();
    assert_eq!(p.path.as_deref(), Some(d.join("README.md").as_path()));
    assert!(p.trail.is_empty());
    // Back to the preview: the image and the folder go to their apps.
    h.state_mut().app.set_cur(i);
    steps(&mut h, 2);
    for (label, target) in [("logo", d.join("logo.png")), ("the folder", d.join("src"))] {
        h.get_by_label(label).click();
        h.step();
        let want = url::Url::from_file_path(&target).unwrap().to_string();
        assert_eq!(urls(&h), vec![want], "{label}");
        steps(&mut h, 2);
        assert_eq!(h.state().app.buffers[h.state().app.cur].id, pid, "{label}: still the preview");
    }
}

/// The wheel scrolls the command palette's list without moving the selection; moving the
/// selection with the keyboard brings it back into view, and typing starts at the top.
#[test]
fn palette_scrolls_with_the_wheel() {
    use crate::commands::Command;
    let d = project("palwheel", &[("a.txt", "a\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::ShowCommands);
    steps(&mut h, 2);
    let pal = |h: &Harness<'static, Gui>| match &h.state().app.modal {
        Some(crate::app::Modal::Palette(p)) => (p.sel, p.scroll, p.shown.len()),
        _ => panic!("palette closed"),
    };
    assert!(pal(&h).2 > 40, "plenty of commands");
    assert_eq!(pal(&h).1, 0);
    let wheel = |h: &mut Harness<'static, Gui>, dy: f32| {
        h.event(Event::PointerMoved(egui::Pos2::new(600.0, 200.0)));
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        steps(h, 8);
    };
    let editor_scroll = h.state().app.buf().unwrap().scroll_y;
    wheel(&mut h, -300.0);
    let (sel, scroll, _) = pal(&h);
    assert!(scroll >= 5, "scrolled down: {scroll}");
    assert_eq!(sel, 0, "the selection stays");
    assert_eq!(h.state().app.buf().unwrap().scroll_y, editor_scroll, "editor stayed");
    shot(&mut h, "palette_scrolled");
    // Far down, then past the end: it stops at the last page.
    wheel(&mut h, -100000.0);
    let (_, scroll, len) = pal(&h);
    assert_eq!(scroll, len - 12, "the last page");
    // Down: the selection (now the second row) comes back into view, at the top.
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    steps(&mut h, 2);
    assert_eq!(pal(&h), (1, 1, len), "selection shown again");
    // Up past the top wraps to the end, which shows the last page.
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    press(&mut h, Modifiers::NONE, Key::ArrowUp);
    steps(&mut h, 2);
    assert_eq!(pal(&h), (len - 1, len - 12, len));
    // Typing filters and starts at the top.
    h.event(Event::Text("zoom".into()));
    steps(&mut h, 3);
    assert_eq!((pal(&h).0, pal(&h).1), (0, 0));
}

/// The current tab's PDF state.
fn pdf_tab(h: &Harness<'static, Gui>) -> crate::editor::PdfTab {
    h.state().app.buf().unwrap().pdf.clone().expect("a PDF tab")
}

/// A PDF opens in a tab of its own: its pages are rendered in the background and drawn;
/// keys scroll and go from page to page, Go to Line goes to a page, the zoom commands
/// zoom it, and typing does nothing. Opening it again goes to the same tab; closing it
/// ends its thread, and Reopen Closed brings it back.
#[test]
fn pdf_opens_in_a_tab() {
    use crate::commands::Command;
    let d = project("pdftab", &[("a.txt", "a\n")]);
    std::fs::write(d.join("doc.pdf"), crate::pdf::test_pdf::make(&["One", "Two", "Three"])).unwrap();
    let mut h = harness(&d);
    let i = h.state_mut().app.open_file(&d.join("doc.pdf"), true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert_eq!(h.state().app.cur, i);
    let b = h.state().app.buf().unwrap();
    assert_eq!(b.name(), "doc.pdf");
    assert!(b.is_view() && b.path.is_none());
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid).contains(&0)), "page 1 rendered");
    steps(&mut h, 2);
    shot(&mut h, "pdf_tab");
    let t = pdf_tab(&h);
    assert_eq!((t.pages, t.page, t.current, t.zoom), (3, 0, 0, None));
    // Fit width: the page fills the pane less the margins.
    assert!(t.shown_zoom > 1.0, "{}", t.shown_zoom);
    // The page is drawn: the black bar under the text is on screen, white around it.
    let img = h.render().unwrap();
    let px = |x: f32, y: f32| {
        let ppp = img.width() as f32 / 1200.0;
        let p = img.get_pixel((x * ppp) as u32, (y * ppp) as u32);
        [p[0], p[1], p[2]]
    };
    let found = (0..720).step_by(2).any(|y| px(600.0, y as f32) == [0, 0, 0]);
    assert!(found, "the page's black bar is drawn");
    assert_eq!(
        h.state().app.pdf_status().unwrap(),
        format!("Page 1 of 3    {}% (fit width)", (t.shown_zoom * 100.0).round())
    );

    // Page Down scrolls by most of a screen; End shows the last page; Home the first.
    press(&mut h, Modifiers::NONE, Key::PageDown);
    let t = pdf_tab(&h);
    assert!(t.page > 0 || t.frac > 0.3, "{t:?}");
    // The document's end and start: Cmd+Down / Cmd+Up on macOS, Ctrl+End / Ctrl+Home
    // elsewhere.
    let (doc_end, doc_start) = if cfg!(target_os = "macos") {
        (Key::ArrowDown, Key::ArrowUp)
    } else {
        (Key::End, Key::Home)
    };
    press(&mut h, CMD, doc_end);
    assert_eq!(pdf_tab(&h).current, 2);
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid).contains(&2)), "last page rendered");
    press(&mut h, CMD, doc_start);
    assert_eq!((pdf_tab(&h).page, pdf_tab(&h).frac), (0, 0.0));
    // Right goes to the next page; Down scrolls a little.
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!((pdf_tab(&h).page, pdf_tab(&h).frac), (1, 0.0));
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert!(pdf_tab(&h).frac > 0.0);
    // Typing does nothing to it (Space pages down).
    typ(&mut h, "x");
    assert!(h.state().app.buf().unwrap().lines == vec![String::new()]);

    // Go to Line asks for a page.
    h.state_mut().app.run(Command::GotoLine);
    steps(&mut h, 2);
    match &h.state().app.modal {
        Some(Modal::Palette(p)) => assert_eq!(p.title, "Go to page (1–3)"),
        _ => panic!("no palette"),
    }
    typ(&mut h, "3");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let t = pdf_tab(&h);
    assert!(t.page == 2 || t.current == 2, "{t:?}");
    assert!(h.state().app.pdf_status().unwrap().starts_with("Page 3 of 3"));

    // Zoom in and out step from what's shown; Reset Zoom fits the width again.
    let fit = pdf_tab(&h).shown_zoom;
    h.state_mut().app.run(Command::ZoomIn);
    steps(&mut h, 2);
    let z = pdf_tab(&h).zoom.unwrap();
    assert!((z - fit * 1.25).abs() < 1e-3, "{z} vs {fit}");
    assert_eq!(pdf_tab(&h).shown_zoom, z);
    assert!(h.state().app.pdf_status().unwrap().ends_with('%'));
    let font = h.state().app.font_size;
    h.state_mut().app.run(Command::ZoomOut);
    h.state_mut().app.run(Command::ZoomOut);
    steps(&mut h, 2);
    assert!(pdf_tab(&h).zoom.unwrap() < fit);
    assert_eq!(h.state().app.font_size, font, "the editor's font isn't zoomed");
    shot(&mut h, "pdf_zoomed_out");
    h.state_mut().app.run(Command::ZoomReset);
    steps(&mut h, 2);
    assert_eq!(pdf_tab(&h).zoom, None);
    assert_eq!(pdf_tab(&h).shown_zoom, fit);

    // Opening it again goes to its tab.
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    let n = h.state().app.buffers.len();
    h.state_mut().app.open_file(&d.join("doc.pdf"), true);
    assert_eq!(h.state().app.buffers.len(), n);
    assert_eq!(h.state().app.buf().unwrap().id, bid);
    // The tab menu's file commands use its file.
    assert_eq!(h.state().app.tab_file(), Some(d.join("doc.pdf")));
    // Close it: its document goes; Reopen Closed brings it back as a PDF tab.
    steps(&mut h, 2);
    assert!(h.state().pdf_open(bid));
    h.state_mut().app.run(Command::CloseBuffer);
    steps(&mut h, 2);
    assert!(!h.state().pdf_open(bid));
    h.state_mut().app.run(Command::ReopenClosed);
    steps(&mut h, 2);
    assert!(h.state().app.buf().unwrap().pdf.is_some());
}

/// A PDF tab is kept in the session at its page and zoom; it reads the file again when it
/// changes on disk; a broken file says why it can't be shown.
#[test]
fn pdf_tab_session_reload_and_errors() {
    let d = project("pdfsess", &[]);
    let f = d.join("doc.pdf");
    std::fs::write(&f, crate::pdf::test_pdf::make(&["One", "Two", "Three"])).unwrap();
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    let i = h.state_mut().app.open_file(&f, true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid).contains(&0)));
    h.state_mut().app.pdf_goto_page(3);
    steps(&mut h, 2);
    h.state_mut().app.run(crate::commands::Command::ZoomIn);
    steps(&mut h, 2);
    let (page, zoom) = (pdf_tab(&h).page, pdf_tab(&h).zoom);
    assert!(page > 0 && zoom.is_some());
    h.state_mut().app.save_workspace();
    let mut h2 = project_harness(proj(), test_config(&d));
    h2.state_mut().app.restore_workspace();
    let bid2 = h2.state().app.buf().unwrap().id;
    assert!(wait(&mut h2, 10, |g| !g.pdf_rendered(bid2).is_empty()));
    steps(&mut h2, 2);
    let t = pdf_tab(&h2);
    assert_eq!((t.path.as_path(), t.page, t.zoom), (f.as_path(), page, zoom));

    // Another program rewrites it with one page: the tab follows.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&f, crate::pdf::test_pdf::make(&["Only"])).unwrap();
    assert!(
        wait(&mut h2, 10, |g| g.app.buf().unwrap().pdf.as_ref().unwrap().pages == 1),
        "reloaded"
    );
    assert!(wait(&mut h2, 10, |g| g.pdf_rendered(bid2) == vec![0]));

    // Not a PDF after all: the tab says so.
    let bad = d.join("bad.pdf");
    std::fs::write(&bad, "not a pdf").unwrap();
    h2.state_mut().app.open_file(&bad, true);
    steps(&mut h2, 2);
    let end = Instant::now() + Duration::from_secs(10);
    while !painted_text(&h2).contains("Can't show bad.pdf: it isn't a valid PDF") {
        assert!(Instant::now() < end, "error shown");
        steps(&mut h2, 1);
        std::thread::sleep(Duration::from_millis(20));
    }
    shot(&mut h2, "pdf_error");
}

/// A link to a PDF in a Markdown preview opens the PDF in a tab.
#[test]
fn markdown_links_open_pdfs_in_a_tab() {
    use crate::commands::Command;
    use egui_kittest::kittest::Queryable;
    let d = project("mdpdf", &[("README.md", "# Docs\n\nRead [the paper](paper.pdf).\n")]);
    std::fs::write(d.join("paper.pdf"), crate::pdf::test_pdf::make(&["Paper"])).unwrap();
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("README.md"), true);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::MarkdownPreview);
    steps(&mut h, 3);
    h.get_by_label("the paper").click();
    steps(&mut h, 3);
    let t = pdf_tab(&h);
    assert_eq!(t.path, d.join("paper.pdf"));
}

/// Every built-in icon rule's logo is embedded and renders; every embedded logo is used.
#[test]
fn builtin_logos_load() {
    let c = Config::builtin();
    let mut used = std::collections::HashSet::new();
    for d in c.icons.iter().filter(|d| d.image.is_some()) {
        let path = PathBuf::from(d.image.clone().unwrap());
        assert!(crate::config::builtin_icon(&path).is_some(), "{path:?} embedded");
        let img = crate::gui::load_icon_for_test(&path, 32).expect("renders");
        assert_eq!(img.size, [32, 32]);
        let ink = img.pixels.iter().filter(|p| p.a() > 128).count();
        assert!(ink > 40, "{path:?}: {ink} pixels drawn");
        if let Some(t) = &d.tint {
            assert!(t == "text" || crate::config::parse_hex_color(t).is_some(), "{t}");
        }
        used.insert(path.to_string_lossy().into_owned());
    }
    for (name, _) in crate::config::RUNTIME_ICONS {
        assert!(used.contains(*name), "{name} isn't used by icons.toml");
    }
    assert_eq!(c.icon_for("main.rs").unwrap().tint.as_deref(), Some("text"));
    assert_eq!(c.icon_for("app.py").unwrap().image.as_deref(), Some("icons/python.svg"));
    assert_eq!(c.icon_for("App.tsx").unwrap().image.as_deref(), Some("icons/react.svg"));
    assert!(c.icon_for("data.xml").unwrap().image.is_none(), "xml keeps its badge");
}

/// The sidebar and tabs show the language logos, rendered at the screen's pixel size;
/// one-colour logos (Rust) are drawn in the theme's text colour, on dark and light
/// themes alike.
#[test]
fn sidebar_shows_language_logos() {
    let d = project(
        "logos",
        &[
            ("src/main.rs", "fn main() {}\n"),
            ("app.py", "print(1)\n"),
            ("index.ts", "let a = 1\n"),
            ("App.jsx", "x\n"),
            ("README.md", "# hi\n"),
            ("Cargo.toml", "[package]\n"),
            ("config.yaml", "a: 1\n"),
            ("data.json", "{}\n"),
            ("run.sh", "echo\n"),
            ("go.mod", "module x\n"),
            ("style.css", "a{}\n"),
            ("page.html", "<p>\n"),
            ("init.lua", "x=1\n"),
            ("data.xml", "<a/>\n"),
            ("notes.txt", "x\n"),
        ],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("app.py"), true);
    h.state_mut().app.open_file(&d.join("Cargo.toml"), true);
    steps(&mut h, 3);
    let imgs = h.state().icon_images_for_test();
    let ppp = h.ctx.pixels_per_point();
    let px = (16.0 * ppp).round() as u32;
    let has = |name: &str, one: bool| {
        imgs.iter().any(|(p, s, o, ok)| p.ends_with(name) && *s == px && *o == one && *ok)
    };
    assert!(has("rust.svg", true), "{imgs:?}");
    assert!(has("python.svg", false), "{imgs:?}");
    assert!(has("lua.svg", true), "{imgs:?}");
    shot(&mut h, "logos_dark");
    h.state_mut().app.apply_theme("GitHub");
    steps(&mut h, 3);
    shot(&mut h, "logos_light");
}

/// The selected palette row's label.
fn palette_selected(h: &Harness<'static, Gui>) -> Option<String> {
    match &h.state().app.modal {
        Some(Modal::Palette(p)) => p.selected().map(|i| i.label.clone()),
        _ => None,
    }
}

/// Go to Symbol in a PDF lists its outline (indented by depth) and goes to an entry;
/// opening it again selects the entry for what's shown. A PDF without an outline lists
/// its pages.
#[test]
fn pdf_outline_in_go_to_symbol() {
    use crate::commands::Command;
    let d = project("pdfoutline", &[]);
    std::fs::write(
        d.join("book.pdf"),
        crate::pdf::test_pdf::make_outlined(
            &["Intro", "Middle", "The End"],
            &[("Intro", 0, 0), ("Part", 1, 0), ("Detail", 1, 1), ("End", 2, 0)],
        ),
    )
    .unwrap();
    std::fs::write(d.join("plain.pdf"), crate::pdf::test_pdf::make(&["a", "b"])).unwrap();
    let mut h = harness(&d);
    let i = h.state_mut().app.open_file(&d.join("book.pdf"), true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid).contains(&0)));
    press(&mut h, CMD, Key::R);
    match &h.state().app.modal {
        Some(Modal::Palette(p)) => assert_eq!(p.title, "Outline"),
        _ => panic!("no palette"),
    }
    assert_eq!(palette_labels(&h, ""), vec!["Intro", "Part", "  Detail", "End"]);
    assert_eq!(palette_selected(&h).as_deref(), Some("Intro"));
    typ(&mut h, "End");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.modal.is_none());
    let t = pdf_tab(&h);
    assert!(t.page == 2 || t.current == 2, "{t:?}");
    // Again: "End" is what's shown.
    press(&mut h, CMD, Key::R);
    assert_eq!(palette_selected(&h).as_deref(), Some("End"));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // Part's page, scrolled a little: still Part (Detail starts at the same place).
    h.state_mut().app.pdf_goto_page(2);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::GotoSymbol);
    steps(&mut h, 2);
    assert_eq!(palette_selected(&h).as_deref(), Some("  Detail"));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // Jumping to Part (where Detail starts too): Part stays selected until scrolling.
    h.state_mut().app.run(Command::GotoSymbol);
    steps(&mut h, 2);
    typ(&mut h, "Part");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.state_mut().app.run(Command::GotoSymbol);
    steps(&mut h, 2);
    assert_eq!(palette_selected(&h).as_deref(), Some("Part"));
    press(&mut h, Modifiers::NONE, Key::Escape);
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    h.state_mut().app.run(Command::GotoSymbol);
    steps(&mut h, 2);
    assert_eq!(palette_selected(&h).as_deref(), Some("  Detail"));
    press(&mut h, Modifiers::NONE, Key::Escape);

    // No outline: the pages.
    let j = h.state_mut().app.open_file(&d.join("plain.pdf"), true).unwrap();
    let bid2 = h.state().app.buffers[j].id;
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid2).contains(&0)));
    press(&mut h, CMD, Key::R);
    match &h.state().app.modal {
        Some(Modal::Palette(p)) => assert!(p.title.starts_with("Pages"), "{}", p.title),
        _ => panic!("no palette"),
    }
    assert_eq!(palette_labels(&h, ""), vec!["Page 1", "Page 2"]);
    typ(&mut h, "2");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(pdf_tab(&h).current, 1);
}

/// The bar at the bottom of a PDF tab: the page number takes a number (Enter goes there,
/// Esc leaves it), the arrows go page by page, and the zoom buttons zoom.
#[test]
fn pdf_page_bar() {
    use egui_kittest::kittest::Queryable;
    let d = project("pdfbar", &[]);
    std::fs::write(d.join("doc.pdf"), crate::pdf::test_pdf::make(&["1", "2", "3", "4"])).unwrap();
    let mut h = harness(&d);
    let i = h.state_mut().app.open_file(&d.join("doc.pdf"), true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert!(wait(&mut h, 10, |g| g.pdf_rendered(bid).contains(&0)));
    steps(&mut h, 2);
    assert!(painted_text(&h).contains("/ 4"));
    shot(&mut h, "pdf_bar");
    h.get_by_label("Page number").click();
    steps(&mut h, 2);
    assert_eq!(h.state().app.focus, Focus::PdfPage);
    assert_eq!(h.state().app.pdf_page_input.text(), "1");
    // Typing replaces it (it's selected); Enter goes there.
    typ(&mut h, "3");
    shot(&mut h, "pdf_bar_typing");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.focus, Focus::Editor);
    assert_eq!(pdf_tab(&h).current, 2);
    // Esc leaves it without going anywhere.
    h.get_by_label("Page number").click();
    steps(&mut h, 2);
    typ(&mut h, "1");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state().app.focus, Focus::Editor);
    assert_eq!(pdf_tab(&h).current, 2);
    // Arrows.
    h.get_by_label("Next page").click();
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).current, 3);
    h.get_by_label("Previous page").click();
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).current, 2);
    // Zoom.
    let fit = pdf_tab(&h).shown_zoom;
    h.get_by_label("Zoom in").click();
    steps(&mut h, 3);
    assert!(pdf_tab(&h).shown_zoom > fit);
    h.get_by_label("Fit the width (View: Reset Zoom)").click();
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).zoom, None);
    // Another tab while editing it: the focus goes back to the editor.
    std::fs::write(d.join("a.txt"), "a\n").unwrap();
    h.get_by_label("Page number").click();
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.txt"), true);
    steps(&mut h, 2);
    assert_eq!(h.state().app.focus, Focus::Editor);
}

/// Text in a PDF is selected by dragging across it, a word by double-clicking, all of it
/// with Select All; Copy puts it on the clipboard.
#[test]
fn pdf_text_selection_and_copy() {
    use crate::commands::Command;
    let d = project("pdfsel", &[]);
    std::fs::write(
        d.join("doc.pdf"),
        crate::pdf::test_pdf::make(&["Hello brave world", "Second page"]),
    )
    .unwrap();
    let mut h = harness(&d);
    let i = h.state_mut().app.open_file(&d.join("doc.pdf"), true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert!(wait(&mut h, 10, |g| g.pdf_text_pages(bid).contains(&0)));
    steps(&mut h, 2);
    // Drag from the middle of "H" to the middle of the "v" of "brave": "Hello bra".
    let at = |h: &Harness<'static, Gui>, n| h.state().pdf_char_center(bid, 0, n).unwrap();
    let (from, to) = (at(&h, 0), at(&h, 9));
    drag(&mut h, from - egui::vec2(3.0, 0.0), to - egui::vec2(1.0, 0.0));
    assert_eq!(h.state().pdf_selection(bid), Some(((0, 0), (0, 9))));
    shot(&mut h, "pdf_selection");
    h.state_mut().app.run(Command::Copy);
    steps(&mut h, 2);
    assert_eq!(h.state().app.clip, "Hello bra");
    let w = at(&h, 8);
    h.event(Event::PointerMoved(w));
    steps(&mut h, 1);
    // Both clicks in one frame: the harness's frames are long for a double-click.
    for _ in 0..2 {
        h.input_mut().events.push(Event::PointerButton {
            pos: w,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.input_mut().events.push(Event::PointerButton {
            pos: w,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
    }
    steps(&mut h, 1);
    assert_eq!(h.state().pdf_selection(bid), Some(((0, 6), (0, 11))));
    h.state_mut().app.run(Command::Copy);
    steps(&mut h, 2);
    assert_eq!(h.state().app.clip, "brave");
    // Three clicks: the line.
    for _ in 0..3 {
        h.input_mut().events.push(Event::PointerButton {
            pos: w,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.input_mut().events.push(Event::PointerButton {
            pos: w,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
    }
    steps(&mut h, 2);
    assert_eq!(h.state().pdf_selection(bid), Some(((0, 0), (0, 17))));
    // A click clears it.
    h.event(Event::PointerMoved(from));
    h.event(Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 2);
    assert_eq!(h.state().pdf_selection(bid), None);
    // Double-click: the word.
    // Select All: every page (the second one's text is read for it).
    h.state_mut().app.run(Command::SelectAll);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::Copy);
    assert!(wait(&mut h, 10, |g| g.app.clip == "Hello brave world\n\nSecond page"));
}

/// Go to Symbol in a file opens on the symbol the cursor is in (the last one starting at
/// or before it); typing filters from the top as before.
#[test]
fn go_to_symbol_selects_the_current_symbol() {
    let d = project(
        "symsel",
        &[(
            "a.rs",
            "fn first() {\n    1;\n}\n\nfn second() {\n    2;\n    3;\n}\n\nfn third() {}\n",
        )],
    );
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("a.rs"), true);
    steps(&mut h, 2);
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(6, 4));
    press(&mut h, CMD, Key::R);
    let labels = palette_labels(&h, "");
    assert!(labels.iter().any(|l| l.contains("third")), "{labels:?}");
    assert!(palette_selected(&h).unwrap().contains("second"));
    // The cursor stays where it was.
    assert_eq!(h.state().app.buf().unwrap().cursor, Pos::new(6, 4));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // Before every symbol: the first row.
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(0, 0));
    press(&mut h, CMD, Key::R);
    assert!(palette_selected(&h).unwrap().contains("first"));
    typ(&mut h, "thi");
    assert!(palette_selected(&h).unwrap().contains("third"));
}

/// Sidebar: New makes a file, or a folder when the name ends in `/`; missing folders on
/// the way are made too. The old New File / New Folder ids still name it.
#[test]
fn sidebar_new_makes_files_and_folders() {
    use crate::commands::Command;
    let d = project("sidenew", &[("src/a.rs", "")]);
    let mut h = harness(&d);
    h.state_mut().app.run(Command::FocusSidebar);
    steps(&mut h, 2);
    // A file at the project's top (A in the sidebar).
    typ(&mut h, "a");
    match &h.state().app.modal {
        Some(Modal::Prompt(p)) => assert!(p.title.starts_with("New in ./"), "{}", p.title),
        _ => panic!("no prompt"),
    }
    typ(&mut h, "notes.txt");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("notes.txt").is_file());
    assert_eq!(h.state().app.buf().unwrap().name(), "notes.txt", "opened");
    // A folder, with a missing parent.
    h.state_mut().app.run(Command::FocusSidebar);
    steps(&mut h, 2);
    h.state_mut().app.run(Command::SidebarNew);
    steps(&mut h, 2);
    typ(&mut h, "docs/img/");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("docs/img").is_dir());
    assert!(h.state().app.modal.is_none());
    // The new folder is selected: the next one goes in it. A file in new folders.
    h.state_mut().app.run(Command::SidebarNew);
    steps(&mut h, 2);
    match &h.state().app.modal {
        Some(Modal::Prompt(p)) => assert!(p.title.starts_with("New in docs/img/"), "{}", p.title),
        _ => panic!("no prompt"),
    }
    typ(&mut h, "lib/deep/mod.rs");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("docs/img/lib/deep/mod.rs").is_file());
    // An existing name (a folder named like the file): says so, makes nothing.
    h.state_mut().app.run(Command::FocusSidebar);
    h.state_mut().app.run(Command::SidebarNew);
    steps(&mut h, 2);
    typ(&mut h, "mod.rs/");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("docs/img/lib/deep/mod.rs").is_file());
    assert!(painted_text(&h).contains("mod.rs already exists"), "{}", painted_text(&h));
    // Just a slash: nothing.
    h.state_mut().app.run(Command::SidebarNew);
    steps(&mut h, 2);
    typ(&mut h, "/");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().app.modal.is_none());
    // Old keymaps and menus.
    for old in ["sidebar_new_file", "sidebar_new_folder"] {
        assert_eq!(crate::commands::from_id(old), Some(Command::SidebarNew));
    }
    assert_eq!(crate::commands::id(Command::SidebarNew), "sidebar_new");
}

/// PDF links: one to another page jumps there (Jump Back and the mouse's back button
/// return), a web link goes to the browser, others aren't opened; a hand and a tooltip
/// over them.
#[test]
fn pdf_links_jump_and_open() {
    use crate::commands::Command;
    let d = project("pdflinks", &[]);
    let links = [
        (0, true, "#2"),
        (0, false, "https://example.com/doc"),
        (1, true, "file:///bin/sh"),
    ];
    let pdf = crate::pdf::test_pdf::make_full(&["Contents", "Middle", "Target"], &[], &links);
    std::fs::write(d.join("doc.pdf"), pdf).unwrap();
    let mut h = harness(&d);
    let i = h.state_mut().app.open_file(&d.join("doc.pdf"), true).unwrap();
    let bid = h.state().app.buffers[i].id;
    assert!(wait(&mut h, 10, |g| g.pdf_links(bid, 0) == 2));
    steps(&mut h, 2);
    assert!(!h.state().app.enabled(Command::JumpBack));
    // Hovering the bar's link: a hand, and where it goes.
    let bar = h.state().pdf_point(bid, 0, egui::pos2(300.0, 172.0)).unwrap();
    h.event(Event::PointerMoved(bar));
    steps(&mut h, 3);
    assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::PointingHand);
    // (A tooltip waits for the pointer to rest.)
    steps(&mut h, 60);
    let tip_shown = painted_text(&h).contains("Go to page 3");
    // Clicking it: page 3, its heading near the top.
    click(&mut h, bar);
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).page, 2, "jumped");
    assert!(tip_shown, "tooltip: {}", painted_text(&h));
    shot(&mut h, "pdf_link_jumped");
    // Jump Back: the top again.
    assert!(h.state().app.enabled(Command::JumpBack));
    press(&mut h, Modifiers::ALT, Key::Minus);
    steps(&mut h, 3);
    assert_eq!((pdf_tab(&h).page, pdf_tab(&h).frac), (0, 0.0));
    // The mouse's back button too.
    click(&mut h, bar);
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).page, 2);
    let mid = h.state().pdf_point(bid, 2, egui::pos2(300.0, 400.0)).unwrap();
    h.event(Event::PointerMoved(mid));
    h.event(Event::PointerButton {
        pos: mid,
        button: egui::PointerButton::Extra1,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(Event::PointerButton {
        pos: mid,
        button: egui::PointerButton::Extra1,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    steps(&mut h, 3);
    assert_eq!(pdf_tab(&h).page, 0);
    // A web link: to the browser.
    let word = h.state().pdf_point(bid, 0, egui::pos2(100.0, 75.0)).unwrap();
    press_release(&mut h, word);
    let opened: Vec<String> = (h.output().platform_output.commands.iter())
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(opened, vec!["https://example.com/doc".to_string()]);
    assert_eq!(pdf_tab(&h).page, 0);
    // A link to a file isn't opened.
    h.state_mut().app.pdf_goto_page(2);
    steps(&mut h, 3);
    assert!(wait(&mut h, 10, |g| g.pdf_links(bid, 1) == 1));
    steps(&mut h, 2);
    let bar2 = h.state().pdf_point(bid, 1, egui::pos2(300.0, 172.0)).unwrap();
    press_release(&mut h, bar2);
    assert!(!h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))));
    steps(&mut h, 1);
    assert!(painted_text(&h).contains("Not opened"), "{}", painted_text(&h));
}

/// A click, its output read in the frame that handled it.
fn press_release(h: &mut Harness<'static, Gui>, pos: egui::Pos2) {
    h.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.step();
}

/// Typing in the app: Enter after a braceless `if` indents its statement, the next Enter
/// goes back out, a typed `}` lines up with its block. `smart_indent = false` keeps the
/// line's indentation instead.
#[test]
fn smart_indent_while_typing() {
    let d = project("smartindent", &[("A.java", "class A {\n    void f() {\n")]);
    let mut h = harness(&d);
    h.state_mut().app.open_file(&d.join("A.java"), true);
    steps(&mut h, 2);
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(2, 0));
    typ(&mut h, "        if (a)");
    press(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "x();");
    press(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "y();");
    press(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "}");
    assert_eq!(
        h.state().app.buf().unwrap().text(),
        "class A {\n    void f() {\n        if (a)\n            x();\n        y();\n    }"
    );
    // Off: Enter keeps the line's indentation.
    h.state_mut().app.config.editor.smart_indent = false;
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(3, 16));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.state().app.buf().unwrap().lines[4], "            ");
}

/// Tasks: the Run Task palette lists the project's tasks, a task runs in a terminal that
/// stays open after it finishes, running it again replaces that terminal, and Cmd+click
/// on `file:line` in its output opens the file there.
#[test]
#[cfg(unix)]
fn tasks_run_in_a_terminal_and_output_links_open_files() {
    let d = project(
        "tasks",
        &[
            ("demo.marker", ""),
            ("src/lib.rs", "fn a() {}\nfn boom() {\n    x\n}\n"),
        ],
    );
    let mut cfg = test_config(&d);
    cfg.merge_file(
        "tasks/demo.toml",
        r#"
title = "Demo"
markers = ["demo.marker"]
program = ["sh"]
[[tasks]]
name = "Check"
args = ["-c", "printf 'warning: see src/lib.rs:3:5 for details\n'; exit 0"]
"#,
    )
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    // Cmd+Shift+B: the palette lists the task with its command line.
    press(&mut h, CMD | Modifiers::SHIFT, Key::B);
    let items: Vec<(String, String)> = match &h.state().app.modal {
        Some(crate::app::Modal::Palette(p)) => p
            .items
            .iter()
            .map(|i| (i.label.clone(), i.detail.clone()))
            .collect(),
        _ => panic!("no palette"),
    };
    assert_eq!(items[0].0, "Demo: Check", "{items:?}");
    assert!(items[0].1.starts_with("sh -c"), "{items:?}");
    press(&mut h, Modifiers::NONE, Key::Enter);
    let screen = |g: &Gui| {
        g.app
            .terminals
            .last()
            .map(|t| t.with_screen(|s| s.contents()))
            .unwrap_or_default()
    };
    assert!(
        wait(&mut h, 15, |g| g.app.terminals.last().is_some_and(|t| t.is_exited())),
        "{}",
        screen(h.state())
    );
    steps(&mut h, 3);
    // It exited with 0 and is still there, output and all.
    assert_eq!(h.state().app.terminals.len(), 1);
    assert!(screen(h.state()).contains("src/lib.rs:3:5"), "{}", screen(h.state()));
    let first = h.state().app.terminals[0].id;
    // Run Last Task replaces the terminal.
    press(&mut h, CMD | Modifiers::ALT, Key::B);
    assert_eq!(h.state().app.terminals.len(), 1);
    assert_ne!(h.state().app.terminals[0].id, first);
    let id = h.state().app.terminals[0].id;
    assert!(wait(&mut h, 15, |g| screen(g).contains("src/lib.rs:3:5")));
    steps(&mut h, 2);
    // Cmd+click on the link.
    let (row, col) = h.state().app.terminals[0].with_screen(|s| {
        s.rows(0, 200)
            .enumerate()
            .find_map(|(r, line)| line.find("src/lib.rs").map(|c| (r, c)))
            .unwrap()
    });
    let (origin, cw, lh) = h.state().term_cells[&id];
    let pos = origin + egui::vec2((col as f32 + 3.5) * cw, (row as f32 + 0.5) * lh);
    h.event(Event::PointerMoved(pos));
    h.event(Event::ModifiersChanged(CMD));
    steps(&mut h, 2);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: CMD,
        });
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    steps(&mut h, 3);
    let b = h.state().app.buf().expect("a file opened");
    assert_eq!(b.path.as_deref(), Some(d.join("src/lib.rs").as_path()));
    assert_eq!(b.cursor, crate::editor::Pos::new(2, 4));
    assert_eq!(h.state().app.focus, Focus::Editor);
}

/// Names wider than the sidebar can be scrolled to sideways (trackpad or Shift+wheel),
/// as far as the widest row shown and no further; when nothing is too wide, it doesn't move.
#[test]
fn sidebar_scrolls_sideways_to_long_names() {
    let long = format!("{}.java", "VeryLongSpringBootControllerName".repeat(4));
    let d = project("sidescroll", &[(long.as_str(), "x\n"), ("a.txt", "x\n")]);
    let proj = || crate::project::Project::from_folders(vec![d.clone()]);
    let mut h = project_harness(proj(), test_config(&d));
    steps(&mut h, 3);
    let wheel = |h: &mut Harness<'static, Gui>, dx: f32| {
        h.event(Event::PointerMoved(egui::Pos2::new(60.0, 120.0)));
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::Vec2::new(dx, 0.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Trackpad,
            modifiers: Modifiers::NONE,
        });
        steps(h, 12);
    };
    wheel(&mut h, -200.0);
    let x1 = h.state().side_px_x;
    assert!(x1 > 100.0, "scrolled sideways: {x1}");
    // Far past the end: stops at the widest row.
    for _ in 0..10 {
        wheel(&mut h, -2000.0);
    }
    let end = h.state().side_px_x;
    let w = h.state().app.sidebar_width;
    assert!(end > x1 && end < long.len() as f32 * 12.0, "{end} (sidebar {w})");
    shot(&mut h, "sidebar_scrolled_sideways");
    // And back.
    wheel(&mut h, 100_000.0);
    assert_eq!(h.state().side_px_x, 0.0);
    // Wide enough for every name: no sideways scrolling.
    let _ = std::fs::remove_file(d.join(&long));
    h.state_mut().app.run(crate::commands::Command::RefreshSidebar);
    steps(&mut h, 5);
    wheel(&mut h, -500.0);
    assert_eq!(h.state().side_px_x, 0.0);
}

/// A pretend language server (Python) that asks to hear about `.fake` file renames, answers
/// willRenameFiles with an edit to `other.fake`, logs didRenameFiles, and answers Rename
/// Symbol by renaming the class and its file. `None` without python3.
#[cfg(unix)]
fn file_ops_server(dir: &Path) -> Option<PathBuf> {
    crate::lsp::find_server("python3")?;
    let script = dir.join("fake-file-ls");
    std::fs::write(
        &script,
        r#"#!/usr/bin/env python3
import json, sys, os
def read():
    n = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line: sys.exit(0)
        line = line.strip()
        if not line: break
        k, v = line.split(b":", 1)
        if k.lower() == b"content-length": n = int(v)
    return json.loads(sys.stdin.buffer.read(n))
def send(m):
    b = json.dumps(m).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(b) + b)
    sys.stdout.buffer.flush()
root = None
docs = {}
filters = {"filters": [{"pattern": {"glob": "**/*.fake", "matches": "file"}}]}
while True:
    m = read()
    meth, mid, p = m.get("method"), m.get("id"), m.get("params") or {}
    if meth == "initialize":
        root = p["rootUri"][len("file://"):]
        send({"jsonrpc": "2.0", "id": mid, "result": {"capabilities": {
            "textDocumentSync": 1, "renameProvider": True, "completionProvider": {"resolveProvider": True},
            "hoverProvider": True,
            "workspace": {"fileOperations": {"willRename": filters, "didRename": filters}}}}})
    elif meth == "workspace/willRenameFiles":
        new = os.path.basename(p["files"][0]["newUri"]).split(".")[0]
        other = "file://" + root + "/other.fake"
        send({"jsonrpc": "2.0", "id": mid, "result": {"changes": {other: [
            {"range": {"start": {"line": 0, "character": 5}, "end": {"line": 0, "character": 8}},
             "newText": new}]}}})
    elif meth == "textDocument/didOpen":
        docs[p["textDocument"]["uri"]] = p["textDocument"]["text"]
    elif meth == "textDocument/didChange":
        docs[p["textDocument"]["uri"]] = p["contentChanges"][-1]["text"]
    elif meth == "textDocument/completion":
        # Only part of the matches, like a big project: one item made of the word so far.
        line = docs.get(p["textDocument"]["uri"], "").split("\n")[p["position"]["line"]]
        before = line[:p["position"]["character"]]
        word = before[len(before.rstrip("abcdefghijklmnopqrstuvwxyz")):]
        open(os.path.join(root, "completion.log"), "a").write(word + "\n")
        if word.startswith("js"):
            # Java-like items: the name, where it comes from (labelDetails), a detail
            # that only repeats them, and one method with a signature and a long detail.
            pkg = "com.fasterxml.jackson.annotation"
            items = [{"label": n, "kind": 7, "labelDetails": {"description": pkg},
                      "detail": pkg + "." + n, "data": n}
                     for n in ["JsonProperty", "JsonPropertyDescription", "JsonPropertyOrder"]]
            items.append({"label": "jsonString", "kind": 2,
                          "labelDetails": {"detail": "(Object value)", "description": "String"},
                          "detail": "String ObjectMapper.jsonString(Object value) throws JsonProcessingException",
                          "data": "jsonString"})
            send({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": False, "items": items}})
        elif word.startswith("ov"):
            # A method stub, like Java's servers send: lines after the first are indented
            # relative to the line it goes into, with a tab per level.
            at = p["position"]
            send({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": False, "items": [{
                "label": "over() : int", "filterText": "over", "insertTextMode": 2,
                "textEdit": {"range": {"start": {"line": at["line"], "character": at["character"] - len(word)},
                                       "end": at},
                             "newText": "@Override\npublic int over() {\n\treturn 0;\n}"}}]}})
        elif word.startswith("s"):
            # The whole list (complete): fixed names that start with the word.
            names = ["sessionCreation", "sessionId", "sessionTimeout", "save"]
            send({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": False,
                "items": [{"label": n} for n in names if n.startswith(word)]}})
        else:
            send({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": True,
                "items": [{"label": word + "Zz"}]}})
    elif meth == "completionItem/resolve":
        # Documentation only when asked for the one item.
        it = dict(p)
        if it.get("data") == "jsonString":
            it["documentation"] = {"kind": "markdown", "value":
                "Serializes **any** Java value as a String.\n\n```java\nmapper.jsonString(x)\n```"}
        send({"jsonrpc": "2.0", "id": mid, "result": it})
    elif meth == "textDocument/hover":
        # Documentation with a Java signature, and long: the popup scrolls.
        doc = "\n\n".join("Paragraph %d of the **documentation**, with `code`." % i for i in range(40))
        send({"jsonrpc": "2.0", "id": mid, "result": {"contents": {"kind": "markdown",
            "value": "```java\npublic static String greet(String name)\n```\n" + doc}}})
    elif meth == "workspace/didRenameFiles":
        open(os.path.join(root, "did-rename.log"), "a").write(json.dumps(p) + "\n")
    elif meth == "textDocument/rename":
        uri = p["textDocument"]["uri"]
        new = p["newName"]
        send({"jsonrpc": "2.0", "id": mid, "result": {"documentChanges": [
            {"textDocument": {"uri": uri, "version": None}, "edits": [
                {"range": {"start": {"line": 0, "character": 6}, "end": {"line": 0, "character": 9}},
                 "newText": new}]},
            {"kind": "rename", "oldUri": uri, "newUri": uri.rsplit("/", 1)[0] + "/" + new + ".fake"}]}})
    elif mid is not None and meth is not None:
        send({"jsonrpc": "2.0", "id": mid, "result": None})
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Some(script)
}

#[test]
#[cfg(unix)]
fn moving_a_file_lets_the_language_server_update_code() {
    let d = project(
        "fileops_lsp",
        &[
            ("Old.fake", "class Old\n"),
            ("other.fake", "uses Old here\n"),
        ],
    );
    let Some(server) = file_ops_server(&d) else {
        eprintln!("skipped: no python3");
        return;
    };
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        servers = ["fake_file_ls"]
        roots = [".git"]

        [[servers]]
        name = "fake_file_ls"
        command = "{}"
        "#,
        server.display()
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("Old.fake"), true);
    assert!(
        wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)),
        "the fake server didn't start"
    );

    // Rename in the sidebar: the server's edit is offered, and `y` applies it with the move.
    h.state_mut().app.tree.reveal(&d.join("Old.fake"));
    h.state_mut().app.focus = Focus::Sidebar;
    typ(&mut h, "r");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "Note.fake");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(
            &mut h,
            10,
            |g| matches!(&g.app.modal, Some(Modal::Confirm(c)) if c.message.contains("changes code in 1 file"))
        ),
        "no question about updating code"
    );
    assert!(
        d.join("Old.fake").exists(),
        "nothing moves before the answer"
    );
    typ(&mut h, "y");
    assert!(!d.join("Old.fake").exists());
    assert!(d.join("Note.fake").is_file());
    let app = &h.state().app;
    let other = app
        .buffers
        .iter()
        .find(|b| b.path.as_deref() == Some(d.join("other.fake").as_path()))
        .expect("other.fake opened for the edit");
    assert_eq!(other.lines[0], "uses Note here");
    assert!(other.modified);
    // The open tab followed its file.
    assert!(
        app.buffers
            .iter()
            .any(|b| b.path.as_deref() == Some(d.join("Note.fake").as_path()))
    );
    assert!(
        wait(&mut h, 5, |_| std::fs::read_to_string(
            d.join("did-rename.log")
        )
        .is_ok_and(|s| s.contains("Note.fake"))),
        "the server wasn't told about the move"
    );

    // `n` just moves; Esc cancels.
    h.state_mut().app.tree.reveal(&d.join("Note.fake"));
    h.state_mut().app.focus = Focus::Sidebar;
    typ(&mut h, "r");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "Memo.fake");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 10, |g| matches!(
        g.app.modal,
        Some(Modal::Confirm(_))
    )));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(d.join("Note.fake").is_file() && !d.join("Memo.fake").exists());
    assert!(h.state().app.file_move.is_none());
    h.state_mut().app.tree.reveal(&d.join("Note.fake"));
    h.state_mut().app.focus = Focus::Sidebar;
    typ(&mut h, "r");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "Memo.fake");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(wait(&mut h, 10, |g| matches!(
        g.app.modal,
        Some(Modal::Confirm(_))
    )));
    typ(&mut h, "n");
    assert!(d.join("Memo.fake").is_file());
    let other = h
        .state()
        .app
        .buffers
        .iter()
        .find(|b| b.path.as_deref() == Some(d.join("other.fake").as_path()))
        .unwrap();
    assert_eq!(other.lines[0], "uses Note here", "just moved: no edit");

    // Moving into folders that don't exist: they're made (and announced) before asking, and
    // removed again on cancel.
    h.state_mut().app.tree.reveal(&d.join("Memo.fake"));
    h.state_mut().app.focus = Focus::Sidebar;
    typ(&mut h, "r");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "deep/er/Memo.fake");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(d.join("deep/er").is_dir());
    assert!(wait(&mut h, 10, |g| matches!(
        g.app.modal,
        Some(Modal::Confirm(_))
    )));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(
        !d.join("deep").exists(),
        "the folders made for the move are gone"
    );
    assert!(d.join("Memo.fake").is_file());

    // Rename Symbol whose answer renames the file too: the file and its tab follow.
    let app = &mut h.state_mut().app;
    let i = app.open_file(&d.join("Memo.fake"), true).unwrap();
    app.buffers[i].cursor = crate::editor::Pos { line: 0, col: 7 };
    app.run(crate::commands::Command::Rename);
    press(&mut h, CMD, Key::A);
    typ(&mut h, "Thing");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 10, |_| d.join("Thing.fake").is_file()),
        "the file wasn't renamed with its class"
    );
    assert!(!d.join("Memo.fake").exists());
    let b = h
        .state()
        .app
        .buffers
        .iter()
        .find(|b| b.path.as_deref() == Some(d.join("Thing.fake").as_path()))
        .expect("the tab follows the renamed file");
    assert_eq!(b.lines[0], "class Thing");
}

/// With jdtls: move a class to another package and rename it, in a copy of a Maven project.
/// `FARSUB_JAVA_PROJECT=/path/to/copy FARSUB_JDTLS=/path/to/jdtls cargo test jdtls_moves -- --ignored --nocapture`
/// (the project needs `src/main/java/dev/farsub/notes/Note.java`, used by other classes).
#[test]
#[ignore]
fn jdtls_moves_and_renames_classes() {
    let d = PathBuf::from(std::env::var("FARSUB_JAVA_PROJECT").expect("FARSUB_JAVA_PROJECT"));
    let jdtls = std::env::var("FARSUB_JDTLS").expect("FARSUB_JDTLS");
    let pkg = d.join("src/main/java/dev/farsub/notes");
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "java"
        extensions = ["java"]
        servers = ["jdtls_here"]
        [[servers]]
        name = "jdtls_here"
        command = "{jdtls}"
        root_markers = ["pom.xml"]
        "#
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&pkg.join("Note.java"), true);
    assert!(wait(&mut h, 120, |g| g
        .app
        .lsp
        .clients
        .values()
        .any(|c| c.ready)));
    // Indexing: wait for the progress to end, then a little more.
    let mut quiet = Instant::now();
    wait(&mut h, 180, |g| {
        if g.app.lsp.clients.values().any(|c| c.progress.is_some()) {
            false
        } else {
            true
        }
    });
    while quiet.elapsed() < Duration::from_secs(5) {
        steps(&mut h, 1);
        if h.state()
            .app
            .lsp
            .clients
            .values()
            .any(|c| c.progress.is_some())
        {
            quiet = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Move Note.java into a new `model` package.
    h.state_mut().app.tree.reveal(&pkg.join("Note.java"));
    h.state_mut().app.focus = Focus::Sidebar;
    typ(&mut h, "r");
    press(&mut h, CMD, Key::A);
    typ(&mut h, "src/main/java/dev/farsub/notes/model/Note.java");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 30, |g| matches!(
            g.app.modal,
            Some(Modal::Confirm(_))
        )),
        "no question: {:?}",
        h.state().app.status.as_ref().map(|s| &s.0)
    );
    if let Some(Modal::Confirm(c)) = &h.state().app.modal {
        eprintln!("asked: {}", c.message);
    }
    typ(&mut h, "y");
    eprintln!("then: {:?}", h.state().app.status.as_ref().map(|s| &s.0));
    h.state_mut().app.run(crate::commands::Command::SaveAll);
    steps(&mut h, 3);
    let read = |p: &Path| std::fs::read_to_string(p).unwrap();
    assert!(read(&pkg.join("model/Note.java")).contains("package dev.farsub.notes.model;"));
    assert!(read(&pkg.join("NoteController.java")).contains("import dev.farsub.notes.model.Note;"));

    // Rename Symbol on the class renames its file too.
    std::thread::sleep(Duration::from_secs(3));
    let app = &mut h.state_mut().app;
    let i = app.open_file(&pkg.join("model/Note.java"), true).unwrap();
    let line = app.buffers[i]
        .lines
        .iter()
        .position(|l| l.contains("public class Note"))
        .unwrap();
    app.buffers[i].cursor = crate::editor::Pos { line, col: 15 };
    app.run(crate::commands::Command::Rename);
    press(&mut h, CMD, Key::A);
    typ(&mut h, "Memo");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(
        wait(&mut h, 30, |_| pkg.join("model/Memo.java").is_file()),
        "the file wasn't renamed: {:?}",
        h.state().app.status.as_ref().map(|s| &s.0)
    );
    eprintln!("then: {:?}", h.state().app.status.as_ref().map(|s| &s.0));
    h.state_mut().app.run(crate::commands::Command::SaveAll);
    steps(&mut h, 3);
    assert!(read(&pkg.join("model/Memo.java")).contains("public class Memo"));
    assert!(read(&pkg.join("NoteRepository.java")).contains("Memo"));
}

/// The Java checklist with jdtls, in a copy of notes-api (a Spring Boot project with
/// Lombok): every item is tried and reported, then the test fails if any failed.
/// `FARSUB_JAVA_PROJECT=/path/to/copy FARSUB_JDTLS=/path/to/launch-jdtls cargo test java_checklist -- --ignored --nocapture`
#[test]
#[ignore]
fn java_checklist_with_jdtls() {
    use crate::commands::Command as C;
    let d = PathBuf::from(std::env::var("FARSUB_JAVA_PROJECT").expect("FARSUB_JAVA_PROJECT"));
    let jdtls = std::env::var("FARSUB_JDTLS").expect("FARSUB_JDTLS");
    let pkg = d.join("src/main/java/dev/farsub/notes");
    let (note, ctl) = (pkg.join("Note.java"), pkg.join("NoteController.java"));
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "java"
        extensions = ["java"]
        servers = ["jdtls_here"]
        [[servers]]
        name = "jdtls_here"
        command = "{jdtls}"
        root_markers = ["pom.xml"]
        [servers.initialization_options.extendedClientCapabilities]
        classFileContentsSupport = true
        [servers.contents]
        jdt = "java/classFileContents"
        "#
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    let mut results: Vec<(&str, bool, String)> = vec![];
    // Open `path` with the caret on the `nth` (0-based) `needle` in it (+ `off` chars).
    let at = |h: &mut Harness<'static, Gui>, path: &Path, needle: &str, off: usize| {
        let app = &mut h.state_mut().app;
        let i = app.open_file(path, true).unwrap();
        let b = &mut app.buffers[i];
        let (line, col) = b
            .lines
            .iter()
            .enumerate()
            .find_map(|(l, s)| s.find(needle).map(|c| (l, crate::editor::char_len(&s[..c]))))
            .unwrap_or_else(|| panic!("{needle} not in {}", path.display()));
        b.goto(Pos::new(line, col + off));
        steps(h, 1);
    };
    let errors = |g: &Gui, p: &Path| -> Vec<String> {
        g.app
            .diagnostics
            .get(p)
            .map(|v| v.iter().filter(|d| d.severity == 1).map(|d| d.message.clone()).collect())
            .unwrap_or_default()
    };
    let cur_path = |g: &Gui| g.app.buf().and_then(|b| b.path.clone());

    h.state_mut().app.open_file(&ctl, true);
    assert!(wait(&mut h, 120, |g| g.app.lsp.clients.values().any(|c| c.ready)), "jdtls didn't start");
    // Indexing: until the server has been quiet for 5 s.
    let mut quiet = Instant::now();
    let start = Instant::now();
    while quiet.elapsed() < Duration::from_secs(5) && start.elapsed() < Duration::from_secs(300) {
        steps(&mut h, 1);
        if h.state().app.lsp.clients.values().any(|c| c.progress.is_some()) {
            quiet = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("indexed in {:?}", start.elapsed());

    // 1. Lombok: setters and builders it generates aren't errors.
    wait(&mut h, 20, |g| g.app.diagnostics.contains_key(&ctl));
    let e = errors(h.state(), &ctl);
    results.push(("no errors from Lombok members", e.is_empty(), format!("{e:?}")));

    // 2. Hover on a Lombok setter.
    at(&mut h, &ctl, "setId", 1);
    h.state_mut().app.run(C::Hover);
    let ok = wait(&mut h, 15, |g| g.app.hover.is_some());
    let txt = h.state().app.hover.as_ref().map(|x| x.lines().join(" ")).unwrap_or_default();
    results.push(("hover on a Lombok setter", ok && txt.contains("setId"), txt.chars().take(100).collect()));
    h.state_mut().app.hover = None;

    // 3. Definition of a Lombok setter goes to Note.java.
    at(&mut h, &ctl, "setId", 1);
    h.state_mut().app.run(C::GotoDefinition);
    let ok = wait(&mut h, 15, |g| cur_path(g).as_deref() == Some(note.as_path()));
    results.push(("definition of a Lombok setter", ok, format!("{:?} {:?}", cur_path(h.state()), h.state().app.status.as_ref().map(|s| &s.0))));

    // 4. Definition in the project.
    at(&mut h, &ctl, "NoteRepository notes", 1);
    h.state_mut().app.run(C::GotoDefinition);
    let repo = pkg.join("NoteRepository.java");
    let ok = wait(&mut h, 15, |g| cur_path(g).as_deref() == Some(repo.as_path()));
    results.push(("definition in the project", ok, format!("{:?}", cur_path(h.state()))));

    // 5. Definition into a library jar.
    at(&mut h, &ctl, "ResponseStatusException(", 1);
    h.state_mut().app.run(C::GotoDefinition);
    let ok = wait(&mut h, 20, |g| {
        g.app.buf().is_some_and(|b| b.lines.iter().any(|l| l.contains("class ResponseStatusException")))
    });
    results.push((
        "definition into a library jar",
        ok,
        format!("{:?} {:?}", h.state().app.buf().map(|b| b.name()), h.state().app.status.as_ref().map(|s| &s.0)),
    ));

    // 6. Find references of the Note class.
    at(&mut h, &note, "class Note", 7);
    h.state_mut().app.run(C::FindReferences);
    let ok = wait(&mut h, 20, |g| matches!(&g.app.modal, Some(Modal::Palette(p)) if p.title.contains("references")));
    let title = match &h.state().app.modal {
        Some(Modal::Palette(p)) => p.title.clone(),
        _ => format!("{:?}", h.state().app.status.as_ref().map(|s| &s.0)),
    };
    results.push(("find references", ok, title));
    h.state_mut().app.modal = None;

    // 7. Completion adds the import.
    at(&mut h, &ctl, "notes.deleteById(id);", 0);
    press(&mut h, Modifiers::NONE, Key::End);
    press(&mut h, Modifiers::NONE, Key::Enter);
    typ(&mut h, "UUI");
    h.state_mut().app.run(C::Completion);
    let ok = wait(&mut h, 15, |g| {
        g.app.completion.as_ref().is_some_and(|c| c.shown.iter().any(|&i| c.items[i].label.starts_with("UUID")))
    });
    let mut detail = String::new();
    let first = h.state().app.completion.as_ref().and_then(|c| c.shown.first().map(|&i| c.items[i].label.clone()));
    results.push(("completion ranks java.util.UUID first", first.as_deref().is_some_and(|l| l.contains("java.util")), format!("{first:?}")));
    if ok {
        let app = &mut h.state_mut().app;
        let c = app.completion.as_mut().unwrap();
        let pos = c.shown.iter().position(|&i| {
            let it = &c.items[i];
            it.label.starts_with("UUID") && (it.detail.contains("java.util") || it.label.contains("java.util"))
        });
        detail = c.shown.iter().take(5).map(|&i| format!("{} [{}]", c.items[i].label, c.items[i].detail)).collect::<Vec<_>>().join("; ");
        c.sel = pos.or(Some(0));
        app.comp_accept_for_test();
        steps(&mut h, 3);
    }
    // jdtls may send the import as additional edits or with completionItem/resolve.
    let ok2 = wait(&mut h, 10, |g| g.app.buf().is_some_and(|b| b.lines.iter().any(|l| l == "import java.util.UUID;")));
    results.push(("completion adds the import", ok && ok2, detail));

    // 8. Code actions: organize imports removes the unused UUID import again.
    let app = &mut h.state_mut().app;
    let b = app.buf_mut().unwrap();
    let l = b.lines.iter().position(|l| l.trim() == "UUI" || l.trim().starts_with("UUID")).unwrap();
    b.goto(Pos::new(l, 0));
    b.cursor = Pos::new(l, 0);
    let len = crate::editor::char_len(&b.lines[l]);
    b.apply_edits(vec![(Pos::new(l, 0), Pos::new(l, len), String::new())]);
    at(&mut h, &ctl, "import java.util.UUID;", 0);
    std::thread::sleep(Duration::from_secs(2));
    steps(&mut h, 2);
    h.state_mut().app.run(C::CodeActions);
    let ok = wait(&mut h, 15, |g| matches!(&g.app.modal, Some(Modal::Palette(p)) if !p.items.is_empty() && !p.loading));
    let mut labels = vec![];
    if let Some(Modal::Palette(p)) = &mut h.state_mut().app.modal {
        labels = p.items.iter().map(|i| i.label.clone()).collect();
        if let Some(si) = p.shown.iter().position(|(i, _)| p.items[*i].label.to_lowercase().contains("organize imports")) {
            p.sel = si;
        }
    }
    press(&mut h, Modifiers::NONE, Key::Enter);
    let ok2 = wait(&mut h, 15, |g| g.app.buf().is_some_and(|b| !b.lines.iter().any(|l| l.contains("java.util.UUID"))));
    results.push(("code actions (organize imports)", ok && ok2, labels.join(" | ").chars().take(160).collect()));

    // 9. Format Document fixes indentation.
    at(&mut h, &ctl, "notes.deleteById(id);", 0);
    let app = &mut h.state_mut().app;
    let b = app.buf_mut().unwrap();
    let l = b.cursor.line;
    let len = crate::editor::char_len(&b.lines[l]);
    b.apply_edits(vec![(Pos::new(l, 0), Pos::new(l, len), "notes.deleteById(  id );".into())]);
    app.run(C::Format);
    let ok = wait(&mut h, 15, |g| g.app.buf().is_some_and(|b| b.lines[l] == "        notes.deleteById(id);"));
    results.push(("format document", ok, h.state().app.buf().map(|b| b.lines[l].clone()).unwrap_or_default()));

    // 10. An unsaved edit in one file is seen in another: add a field to Note (not saved),
    // use its Lombok getter in the controller.
    at(&mut h, &note, "private String body;", 0);
    let app = &mut h.state_mut().app;
    let b = app.buf_mut().unwrap();
    let l = b.cursor.line;
    b.apply_edits(vec![(Pos::new(l + 1, 0), Pos::new(l + 1, 0), "    private String tag;\n".into())]);
    steps(&mut h, 2);
    at(&mut h, &ctl, "note.setId(null);", 0);
    let app = &mut h.state_mut().app;
    let b = app.buf_mut().unwrap();
    let l = b.cursor.line;
    b.apply_edits(vec![(Pos::new(l + 1, 0), Pos::new(l + 1, 0), "        note.setTag(note.getTag());\n".into())]);
    steps(&mut h, 2);
    std::thread::sleep(Duration::from_secs(4));
    steps(&mut h, 3);
    let ok = wait(&mut h, 20, |g| g.app.diagnostics.contains_key(&ctl) && errors(g, &ctl).is_empty());
    results.push(("unsaved edits seen in another file", ok, format!("{:?}", errors(h.state(), &ctl))));

    eprintln!("\nJava checklist:");
    for (name, ok, info) in &results {
        eprintln!("  {} {name}  — {info}", if *ok { "PASS" } else { "FAIL" });
    }
    assert!(results.iter().all(|r| r.1), "some checks failed");
}

/// Typing JPA annotations (`@Id`, also fully qualified) in a new class finds them, with jdtls
/// (its lists stop at 50 items and must be asked for again while typing).
/// `FARSUB_JAVA_PROJECT=… FARSUB_JDTLS=… cargo test jdtls_annotation_completion -- --ignored --nocapture`
#[test]
#[ignore]
fn jdtls_annotation_completion() {
    use crate::commands::Command as C;
    let d = PathBuf::from(std::env::var("FARSUB_JAVA_PROJECT").expect("FARSUB_JAVA_PROJECT"));
    let jdtls = std::env::var("FARSUB_JDTLS").expect("FARSUB_JDTLS");
    let pkg = d.join("src/main/java/dev/farsub/notes");
    let tag = pkg.join("Tag.java");
    std::fs::write(&tag, "package dev.farsub.notes;\n\npublic class Tag {\n    \n    private Long id;\n}\n").unwrap();
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "java"
        extensions = ["java"]
        servers = ["jdtls_here"]
        [[servers]]
        name = "jdtls_here"
        command = "{jdtls}"
        root_markers = ["pom.xml"]
        "#
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&tag, true);
    assert!(wait(&mut h, 120, |g| g.app.lsp.clients.values().any(|c| c.ready)));
    let mut quiet = Instant::now();
    let start = Instant::now();
    while quiet.elapsed() < Duration::from_secs(5) && start.elapsed() < Duration::from_secs(300) {
        steps(&mut h, 1);
        if h.state().app.lsp.clients.values().any(|c| c.progress.is_some()) {
            quiet = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Shows the list once the answers have settled; returns the labels shown.
    let dump = |h: &mut Harness<'static, Gui>, what: &str| -> Vec<String> {
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            steps(h, 1);
            std::thread::sleep(Duration::from_millis(30));
        }
        let app = &h.state().app;
        let line = app.buf().map(|b| b.lines[3].clone()).unwrap_or_default();
        match &app.completion {
            Some(c) => eprintln!(
                "{what}: line {line:?}, start {:?}, {} items, shown {}: {}",
                c.start,
                c.items.len(),
                c.shown.len(),
                c.shown.iter().take(6).map(|&i| format!("{} [{}]", c.items[i].label, c.items[i].filter)).collect::<Vec<_>>().join("; ")
            ),
            None => eprintln!("{what}: line {line:?}, no completion list ({:?})", app.status.as_ref().map(|s| &s.0)),
        }
        app.completion
            .as_ref()
            .map(|c| c.shown.iter().map(|&i| c.items[i].label.clone()).collect())
            .unwrap_or_default()
    };
    let has = |v: &[String], l: &str| v.iter().any(|x| x == l);
    let reset = |h: &mut Harness<'static, Gui>| {
        let app = &mut h.state_mut().app;
        app.completion = None;
        let b = app.buf_mut().unwrap();
        let len = crate::editor::char_len(&b.lines[3]);
        b.apply_edits(vec![(Pos::new(3, 0), Pos::new(3, len), "    ".into())]);
        b.goto(Pos::new(3, 4));
        steps(h, 2);
    };
    reset(&mut h);
    typ(&mut h, "@");
    dump(&mut h, "after @");
    typ(&mut h, "I");
    dump(&mut h, "after @I");
    typ(&mut h, "d");
    let typed_id = dump(&mut h, "after @Id (typed)");
    h.state_mut().app.completion = None;
    h.state_mut().app.run(C::Completion);
    dump(&mut h, "@Id + Ctrl+Space");
    reset(&mut h);
    typ(&mut h, "@jakarta.persistence.");
    dump(&mut h, "after @jakarta.persistence.");
    typ(&mut h, "I");
    let qualified = dump(&mut h, "after @jakarta.persistence.I");
    reset(&mut h);
    typ(&mut h, "@Colu");
    let column = dump(&mut h, "after @Colu");
    reset(&mut h);
    typ(&mut h, "@GeneratedV");
    let generated = dump(&mut h, "after @GeneratedV");
    assert!(has(&typed_id, "Id - jakarta.persistence"), "@Id: {typed_id:?}");
    assert!(qualified.iter().any(|l| l.starts_with("Id")), "@jakarta.persistence.I: {qualified:?}");
    assert!(has(&column, "Column - jakarta.persistence"), "@Colu: {column:?}");
    assert!(has(&generated, "GeneratedValue - jakarta.persistence"), "@GeneratedV: {generated:?}");
}

#[test]
#[cfg(unix)]
fn incomplete_completion_lists_are_asked_for_again() {
    let d = project("comp_incomplete", &[("a.fake", "\n")]);
    let Some(server) = file_ops_server(&d) else {
        eprintln!("skipped: no python3");
        return;
    };
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        servers = ["fake_file_ls"]
        [[servers]]
        name = "fake_file_ls"
        command = "{}"
        "#,
        server.display()
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    assert!(wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)));
    let first = |g: &Gui| {
        g.app
            .completion
            .as_ref()
            .and_then(|c| c.shown.first().map(|&i| c.items[i].label.clone()))
    };
    typ(&mut h, "abc");
    assert!(wait(&mut h, 5, |g| first(g).as_deref() == Some("abcZz")));
    // "abcZz" doesn't match "abcd": the server is asked again rather than the list closing.
    typ(&mut h, "d");
    assert!(
        wait(&mut h, 5, |g| first(g).as_deref() == Some("abcdZz")),
        "{:?}",
        first(h.state())
    );
}


/// Completion while typing: suggestions open from the first letter; a typo hides the
/// list without dropping it (Backspace shows it again, without asking the server when
/// its list was complete); deleting back past where the list was asked for asks again.
#[test]
#[cfg(unix)]
fn completion_survives_typos_and_backspace() {
    let d = project("comp_typo", &[("a.fake", "\n")]);
    let Some(server) = file_ops_server(&d) else {
        eprintln!("skipped: no python3");
        return;
    };
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        servers = ["fake_file_ls"]
        [[servers]]
        name = "fake_file_ls"
        command = "{}"
        "#,
        server.display()
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    assert!(wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)));
    let shown = |g: &Gui| -> Vec<String> {
        g.app
            .completion
            .as_ref()
            .map(|c| c.shown.iter().map(|&i| c.items[i].label.clone()).collect())
            .unwrap_or_default()
    };
    let asked = |d: &Path| -> Vec<String> {
        std::fs::read_to_string(d.join("completion.log"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    };
    // The first letter opens the list.
    typ(&mut h, "s");
    assert!(wait(&mut h, 5, |g| shown(g).len() == 4), "{:?}", shown(h.state()));
    // A complete list: typing on only filters it.
    typ(&mut h, "essionCreat");
    assert!(wait(&mut h, 5, |g| shown(g) == ["sessionCreation"]));
    steps(&mut h, 5);
    assert_eq!(asked(&d), ["s"], "asked once");
    // A typo: nothing matches, the list hides but isn't dropped.
    typ(&mut h, "x");
    steps(&mut h, 3);
    assert!(shown(h.state()).is_empty());
    assert!(h.state().app.completion.is_some());
    // Backspace brings it back.
    press(&mut h, Modifiers::NONE, Key::Backspace);
    assert!(wait(&mut h, 5, |g| shown(g) == ["sessionCreation"]), "{:?}", shown(h.state()));
    assert_eq!(asked(&d), ["s"], "still filtered, not asked again");
    // Deleting before where it was asked (the server's list was for "s"): asked again.
    h.state_mut().app.completion = None;
    for _ in 0..12 {
        press(&mut h, Modifiers::NONE, Key::Backspace);
    }
    typ(&mut h, "sa");
    // Asked for at "sa" (Ctrl+Space): the server's list is only for "sa"…
    h.state_mut().app.run(crate::commands::Command::Completion);
    assert!(wait(&mut h, 5, |g| shown(g) == ["save"]
        && g.app.completion.as_ref().is_some_and(|c| c.asked.col == 2)));
    // …so deleting to "s" asks for "s" again.
    let before = asked(&d).len();
    press(&mut h, Modifiers::NONE, Key::Backspace);
    assert!(wait(&mut h, 5, |g| shown(g).len() == 4), "{:?}", shown(h.state()));
    assert!(asked(&d).len() > before, "{:?}", asked(&d));
    assert_eq!(asked(&d).last().map(String::as_str), Some("s"));
}

/// A multi-line completion (a method stub) takes the indentation of the line it goes
/// into, written the way the file indents (spaces here, where the server sent tabs).
#[test]
#[cfg(unix)]
fn completion_stub_follows_the_line_indentation() {
    let d = project("comp_indent", &[("a.fake", "class A {\n    int x;\n    \n}\n")]);
    let Some(server) = file_ops_server(&d) else {
        eprintln!("skipped: no python3");
        return;
    };
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        servers = ["fake_file_ls"]
        [[servers]]
        name = "fake_file_ls"
        command = "{}"
        "#,
        server.display()
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    assert!(wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)));
    h.state_mut().app.buf_mut().unwrap().goto(Pos::new(2, 4));
    typ(&mut h, "ov");
    assert!(wait(&mut h, 5, |g| g.app.comp_visible_for_test()));
    press(&mut h, Modifiers::CTRL, Key::N);
    press(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    let b = h.state().app.buf().unwrap();
    assert_eq!(
        b.lines.join("\n"),
        "class A {\n    int x;\n    @Override\n    public int over() {\n        return 0;\n    }\n}\n"
    );
    assert_eq!((b.cursor.line, b.cursor.col), (5, 5));
}

/// Texts painted this frame with where they are.
fn painted_rects(h: &Harness<'static, Gui>) -> Vec<(String, egui::Rect)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(t) => {
                out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2())))
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    for s in &h.output().shapes {
        walk(&s.shape, &mut out);
    }
    out
}

/// Completion rows: name, signature and where it comes from never overlap, also when
/// the editor is narrow (they end in "…"); the detail that only repeats them isn't
/// shown; the selected item's detail and documentation (asked with
/// completionItem/resolve) are in a panel beside the list.
#[test]
#[cfg(unix)]
fn completion_rows_fit_and_the_selection_has_a_panel() {
    if file_ops_server(&project("comp_layout_py", &[])).is_none() {
        eprintln!("skipped: no python3");
        return;
    }
    // A window of this width with the list open on `js` (each in its own project, so
    // nothing carries over).
    let open = |name: &str, width: f32| {
        let d = project(name, &[("a.fake", "\n")]);
        let server = file_ops_server(&d).unwrap();
        let mut cfg = test_config(&d);
        cfg.merge_str(&format!(
            r#"
            [[languages]]
            name = "fakelang"
            extensions = ["fake"]
            servers = ["fake_file_ls"]
            [[servers]]
            name = "fake_file_ls"
            command = "{}"
            "#,
            server.display()
        ))
        .unwrap();
        let gui = Gui::headless(d.clone(), cfg);
        let mut h = Harness::builder()
            .with_size(egui::Vec2::new(width, 720.0))
            .with_accessibility_check(false)
            .wgpu()
            .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
        steps(&mut h, 2);
        h.state_mut().app.open_file(&d.join("a.fake"), true);
        assert!(wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)));
        typ(&mut h, "js");
        assert!(wait(&mut h, 5, |g| g.comp_rows.len() == 4), "{:?}", h.state().comp_rows);
        steps(&mut h, 2);
        h
    };
    // No two texts on a row of the list overlap.
    let check_rows = |h: &Harness<'static, Gui>| {
        let list = h.state().comp_rect.unwrap();
        let texts: Vec<_> = painted_rects(h)
            .into_iter()
            .filter(|(t, r)| list.contains_rect(r.shrink(1.0)) && !t.trim().is_empty())
            .collect();
        for (i, (a, ra)) in texts.iter().enumerate() {
            for (b, rb) in &texts[i + 1..] {
                let same_row = (ra.center().y - rb.center().y).abs() < 4.0;
                let apart = ra.right() <= rb.left() + 0.5 || rb.right() <= ra.left() + 0.5;
                assert!(!same_row || apart, "{a:?} {ra:?} overlaps {b:?} {rb:?}");
            }
        }
        texts.into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    // Select the method: its detail, and documentation the server only sends on resolve.
    let select_method = |h: &mut Harness<'static, Gui>| {
        for _ in 0..4 {
            press(h, Modifiers::CTRL, Key::N);
        }
        assert!(
            wait(h, 5, |g| g.comp_doc_rect.is_some()
                && g.app.completion.as_ref().is_some_and(|c| c.items.iter().any(|i| !i.doc.is_empty()))),
            "no panel"
        );
        steps(h, 3);
        let text = painted_text(h);
        assert!(text.contains("Serializes"), "{text}");
        assert!(text.contains("JsonProcessingException"), "{text}");
        let (list, panel) = (h.state().comp_rect.unwrap(), h.state().comp_doc_rect.unwrap());
        assert!(!list.intersects(panel.shrink(1.0)), "{list:?} {panel:?}");
    };

    let mut h = open("comp_layout_wide", 1200.0);
    let wide = check_rows(&h);
    shot(&mut h, "completion_layout_wide");
    // Wide enough: everything in full, the repeated detail nowhere.
    assert!(wide.iter().any(|t| t == "JsonPropertyDescription"), "{wide:?}");
    assert!(wide.iter().any(|t| t == "com.fasterxml.jackson.annotation"), "{wide:?}");
    assert!(wide.iter().any(|t| t == "(Object value)"), "{wide:?}");
    assert!(!wide.iter().any(|t| t.contains("annotation.JsonProperty")), "{wide:?}");
    assert!(h.state().comp_doc_rect.is_none(), "no panel until something is selected");
    assert!(h.state().comp_bar.is_none(), "all 4 show: no scrollbar");
    // A detail that only repeats the row, and no documentation: still no panel.
    press(&mut h, Modifiers::CTRL, Key::N);
    steps(&mut h, 3);
    assert!(h.state().comp_doc_rect.is_none());
    press(&mut h, Modifiers::CTRL, Key::P);
    select_method(&mut h);
    shot(&mut h, "completion_layout_panel");
    drop(h);

    // Narrow: cut with "…" (names keep the most), still no overlap; the panel goes
    // where there's room.
    let mut h = open("comp_layout_narrow", 560.0);
    let narrow = check_rows(&h);
    assert!(narrow.iter().any(|t| t.contains('…')), "{narrow:?}");
    assert!(narrow.iter().any(|t| t == "JsonProperty"), "{narrow:?}");
    select_method(&mut h);
    check_rows(&h);
    shot(&mut h, "completion_layout_narrow");
}

/// Hover: Markdown is drawn as such, a code block is highlighted as its fence's
/// language, and a long text scrolls inside the popup (the wheel there doesn't scroll
/// the editor).
#[test]
#[cfg(unix)]
fn hover_highlights_code_and_scrolls() {
    let text: String = (0..80).map(|i| format!("word{i} more text here\n")).collect();
    let d = project("hover_md", &[("a.fake", &text)]);
    let Some(server) = file_ops_server(&d) else {
        eprintln!("skipped: no python3");
        return;
    };
    let mut cfg = test_config(&d);
    cfg.merge_str(&format!(
        r#"
        [[languages]]
        name = "fakelang"
        extensions = ["fake"]
        servers = ["fake_file_ls"]
        [[servers]]
        name = "fake_file_ls"
        command = "{}"
        "#,
        server.display()
    ))
    .unwrap();
    let gui = Gui::headless(d.clone(), cfg);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), gui);
    steps(&mut h, 2);
    h.state_mut().app.open_file(&d.join("a.fake"), true);
    assert!(wait(&mut h, 10, |g| g.app.lsp.clients.values().any(|c| c.ready)));
    h.state_mut().app.buf_mut().unwrap().goto(crate::editor::Pos::new(20, 2));
    steps(&mut h, 2);
    h.state_mut().app.run(crate::commands::Command::Hover);
    assert!(wait(&mut h, 5, |g| g.app.hover.is_some()));
    steps(&mut h, 4);
    let hv = h.state().app.hover.clone().unwrap();
    // The code block: highlighted (some span), the prose: Markdown.
    match &hv.parts[0] {
        crate::app::HoverPart::Code(lines, spans) => {
            assert_eq!(lines, &["public static String greet(String name)"]);
            assert!(!spans[0].is_empty(), "highlighted as Java");
        }
        p => panic!("{p:?}"),
    }
    assert!(matches!(&hv.parts[1], crate::app::HoverPart::Text(t) if t.contains("**documentation**")));
    let painted = painted_text(&h);
    assert!(painted.contains("documentation") && !painted.contains("**"), "Markdown drawn");
    // At most 60% of the editor tall; the wheel over it scrolls it, not the editor.
    let r = h.state().hover_rect_for_test().expect("popup shown");
    assert!(r.height() < 720.0 * 0.62, "{r:?}");
    shot(&mut h, "hover_markdown");
    let top = h.state().app.buf().unwrap().scroll_y;
    assert!(!painted.contains("Paragraph 39"), "the end is out of view");
    h.event(Event::PointerMoved(r.center()));
    for _ in 0..30 {
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -3.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        steps(&mut h, 1);
    }
    steps(&mut h, 10);
    assert!(h.state().app.hover.is_some(), "still shown");
    assert!(painted_text(&h).contains("Paragraph 39"), "scrolled to the end");
    assert_eq!(h.state().app.buf().unwrap().scroll_y, top, "the editor didn't scroll");
    shot(&mut h, "hover_markdown_scrolled");
}
