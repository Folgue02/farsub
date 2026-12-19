//! Stress tests: big files, very long lines, binary files and long sessions, driven
//! through the real window like the other GUI tests. Ignored by default; they print
//! timings. Run them in a release build:
//! `cargo test --release stress_ -- --ignored --nocapture --test-threads=1`

use super::*;
use crate::commands::Command;

/// The resident memory of this process, in MB.
fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}

/// Run `act`, then frames until the app settles (up to `frames`): (time of the action plus
/// the first frame, slowest frame).
fn timed(h: &mut Harness<'static, Gui>, frames: usize, act: impl FnOnce(&mut Harness<'static, Gui>)) -> (Duration, Duration) {
    let t = Instant::now();
    act(h);
    h.step();
    let first = t.elapsed();
    let mut worst = first;
    for _ in 0..frames {
        let t = Instant::now();
        h.step();
        worst = worst.max(t.elapsed());
    }
    (first, worst)
}

fn report(what: &str, (first, worst): (Duration, Duration)) {
    println!("{what:<48} first {:>8.1} ms   slowest frame {:>8.1} ms   rss {:>7.0} MB",
        first.as_secs_f64() * 1000.0, worst.as_secs_f64() * 1000.0, rss_mb());
}

/// Exercise one open file: open it, scroll through, jump to the end, type, find, save.
fn exercise(h: &mut Harness<'static, Gui>, path: &Path, find: &str) {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    println!("--- {name} ({:.1} MB)", std::fs::metadata(path).unwrap().len() as f64 / 1e6);
    report("open", timed(h, 10, |h| {
        h.state_mut().app.open_file(path, true);
    }));
    let Some(b) = h.state().app.buf() else {
        println!("(not opened: {:?})", h.state().app.status.as_ref().map(|s| s.0.clone()));
        return;
    };
    println!("{:<48} lines {}, syntax {}", "", b.lines.len(), b.hl.syntax);
    report("page down x20", timed(h, 5, |h| {
        for _ in 0..20 {
            h.key_press(Key::PageDown);
            h.step();
        }
    }));
    let (end_mods, end_key) = if cfg!(target_os = "macos") { (CMD, Key::ArrowDown) } else { (Modifiers::CTRL, Key::End) };
    report("jump to end", timed(h, 5, |h| h.key_press_modifiers(end_mods, end_key)));
    report("type 20 chars at the end", timed(h, 5, |h| {
        for _ in 0..20 {
            h.event(Event::Text("x".into()));
            h.step();
        }
    }));
    report("move up/down 50 lines", timed(h, 5, |h| {
        for k in [Key::ArrowUp, Key::ArrowDown] {
            for _ in 0..25 {
                h.key_press(k);
                h.step();
            }
        }
    }));
    report("undo x20", timed(h, 5, |h| {
        for _ in 0..20 {
            h.key_press_modifiers(CMD, Key::Z);
            h.step();
        }
    }));
    report(&format!("find {find:?}"), timed(h, 10, |h| {
        h.state_mut().app.run(Command::Find);
        h.event(Event::Text(find.into()));
        h.step();
        h.key_press(Key::Enter);
    }));
    h.key_press(Key::Escape);
    steps(h, 2);
    report("select all + copy", timed(h, 3, |h| {
        h.state_mut().app.run(Command::SelectAll);
        h.state_mut().app.on_copy(false);
    }));
    h.key_press(Key::ArrowRight);
    report("type, then save", timed(h, 3, |h| {
        h.event(Event::Text("y".into()));
        h.step();
        h.state_mut().app.run(Command::Save);
    }));
    report("close", timed(h, 3, |h| h.state_mut().app.run(Command::CloseBuffer)));
}

fn write_lines(path: &Path, n: usize, line: impl Fn(usize) -> String) {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for i in 0..n {
        writeln!(f, "{}", line(i)).unwrap();
    }
}

#[test]
#[ignore]
fn stress_big_and_odd_files() {
    let d = tmpdir("stress-files");
    // A 50 MB log.
    let log = d.join("server.log");
    write_lines(&log, 600_000, |i| format!("2026-12-19 10:{:02}:{:02}.{:03} INFO  [http-nio-8080-exec-{}] d.f.notes.NoteController : request {i} took {} ms", i / 60 % 60, i % 60, i % 1000, i % 10, i % 97));
    // A minified bundle: one 2 MB line.
    let js = d.join("bundle.min.js");
    let mut s = String::new();
    let mut i = 0;
    while s.len() < 2_000_000 {
        s.push_str(&format!("function f{i}(a,b){{return a+b*{i}}};var v{i}=f{i}(1,2);"));
        i += 1;
    }
    std::fs::write(&js, &s).unwrap();
    // 20 MB of pretty JSON.
    let json = d.join("data.json");
    {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&json).unwrap());
        writeln!(f, "[").unwrap();
        for i in 0..200_000 {
            writeln!(f, "  {{\"id\": {i}, \"title\": \"Note number {i}\", \"tags\": [\"a\", \"b\"], \"done\": {}}}{}", i % 2 == 0, if i < 199_999 { "," } else { "" }).unwrap();
        }
        writeln!(f, "]").unwrap();
    }
    // A big source file: 100k lines of Java.
    let java = d.join("Big.java");
    write_lines(&java, 100_000, |i| {
        if i == 0 { "class Big {".into() } else if i == 99_999 { "}".into() } else { format!("    int f{i}(int x) {{ return x * {i}; }}") }
    });
    // A binary file without a telling extension, and a file of nothing but NULs.
    let bin = d.join("blob");
    std::fs::write(&bin, (0..200_000u32).flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    // Latin-1 text, and a file with CRLF line ends and a 100 KB line in the middle.
    let mut cfg = test_config(&d);
    cfg.editor.word_wrap = std::env::var_os("STRESS_NO_WRAP").is_none();
    println!("word wrap: {}", cfg.editor.word_wrap);
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), Gui::headless(d.clone(), cfg));
    steps(&mut h, 3);
    println!("start rss {:.0} MB", rss_mb());
    exercise(&mut h, &log, "request 599999");
    exercise(&mut h, &js, "f40000(");
    exercise(&mut h, &json, "Note number 199999");
    exercise(&mut h, &java, "f99998");
    println!("--- blob (binary)");
    report("open", timed(&mut h, 3, |h| {
        h.state_mut().app.open_file(&bin, true);
    }));
    println!("{:<48} open files: {}, status: {:?}", "", h.state().app.buffers.len(), h.state().app.status.as_ref().map(|s| s.0.clone()));
    println!("end rss {:.0} MB", rss_mb());
}

#[test]
#[ignore]
fn stress_long_session() {
    let d = tmpdir("stress-session");
    for i in 0..300 {
        let p = d.join(format!("src/pkg{}/File{i}.java", i % 10));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        write_lines(&p, 400, |l| format!("    int f{l}(int x) {{ return x * {i}; }} // file {i}"));
    }
    let mut h = harness(&d);
    steps(&mut h, 3);
    println!("start rss {:.0} MB", rss_mb());
    // 300 tabs.
    let files: Vec<PathBuf> = (0..300).map(|i| d.join(format!("src/pkg{}/File{i}.java", i % 10))).collect();
    report("open 300 files", timed(&mut h, 5, |h| {
        for f in &files {
            h.state_mut().app.open_file(f, true);
        }
    }));
    report("a frame with 300 tabs", timed(&mut h, 20, |_| {}));
    report("Ctrl+Tab through 50", timed(&mut h, 3, |h| {
        for _ in 0..50 {
            h.key_press_modifiers(Modifiers::CTRL, Key::Tab);
            h.step();
        }
        h.event(Event::ModifiersChanged(Modifiers::NONE));
    }));
    report("close all 300", timed(&mut h, 5, |h| {
        for _ in 0..300 {
            h.state_mut().app.run(Command::CloseBuffer);
        }
    }));
    // Open and close the same files 5 times: memory should come back.
    for round in 1..=5 {
        for f in &files {
            h.state_mut().app.open_file(f, true);
        }
        steps(&mut h, 3);
        for _ in 0..300 {
            h.state_mut().app.run(Command::CloseBuffer);
        }
        steps(&mut h, 3);
        println!("open/close round {round}: rss {:.0} MB", rss_mb());
    }
    // A terminal printing 2 million lines (a chatty server log), while the editor stays usable.
    h.state_mut().app.open_file(&files[0], true);
    h.state_mut().app.run(Command::NewTerminal);
    steps(&mut h, 5);
    typ(&mut h, "i=0; while [ $i -lt 2000000 ]; do echo \"line $i of a chatty server log, with some text to fill the row\"; i=$((i+1)); done; echo DONE-$((40+2))");
    let t = Instant::now();
    press(&mut h, Modifiers::NONE, Key::Enter);
    let mut worst = Duration::ZERO;
    let mut frames = 0;
    let done = |g: &Gui| g.app.terminals.last().is_some_and(|t| t.with_screen(|s| s.contents()).contains("DONE-42"));
    while t.elapsed() < Duration::from_secs(240) && !done(h.state()) {
        let f = Instant::now();
        h.step();
        worst = worst.max(f.elapsed());
        frames += 1;
        if frames % 500 == 0 {
            println!("  terminal: {:>5.0} s, {frames} frames, slowest {:.1} ms, rss {:.0} MB", t.elapsed().as_secs_f64(), worst.as_secs_f64() * 1000.0, rss_mb());
        }
    }
    println!("terminal output done: {} in {:.0} s, {frames} frames, slowest frame {:.1} ms, rss {:.0} MB", done(h.state()), t.elapsed().as_secs_f64(), worst.as_secs_f64() * 1000.0, rss_mb());
    report("scroll terminal back 1000 lines", timed(&mut h, 3, |h| {
        let t = h.state_mut().app.terminals.last_mut().unwrap();
        t.scroll(1000);
    }));
    // Typing in the editor while another terminal floods.
    typ(&mut h, "yes 'flooding the terminal with a lot of output' | head -n 3000000 >/dev/stdout");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.state_mut().app.focus = Focus::Editor;
    report("type 50 chars while a terminal floods", timed(&mut h, 5, |h| {
        for _ in 0..50 {
            h.event(Event::Text("z".into()));
            h.step();
        }
    }));
    // 20 terminals.
    report("open 20 terminals", timed(&mut h, 10, |h| {
        for _ in 0..20 {
            h.state_mut().app.run(Command::NewTerminal);
            h.step();
        }
    }));
    report("a frame with 21 terminals", timed(&mut h, 20, |_| {}));
    println!("end rss {:.0} MB", rss_mb());
}

/// Only the one-line minified file (for profiling).
#[test]
#[ignore]
fn stress_one_long_line() {
    let d = tmpdir("stress-long-line");
    let js = d.join("bundle.min.js");
    let mut s = String::new();
    let mut i = 0;
    while s.len() < 2_000_000 {
        s.push_str(&format!("function f{i}(a,b){{return a+b*{i}}};var v{i}=f{i}(1,2);"));
        i += 1;
    }
    std::fs::write(&js, &s).unwrap();
    let mut h = harness(&d);
    steps(&mut h, 3);
    exercise(&mut h, &js, "f40000(");
    println!("=== with word wrap (the default)");
    let mut cfg = test_config(&d);
    cfg.editor.word_wrap = true;
    let mut h = Harness::builder()
        .with_size(egui::Vec2::new(1200.0, 720.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_ui_state(|ui, g: &mut Gui| g.frame(ui), Gui::headless(d.clone(), cfg));
    steps(&mut h, 3);
    exercise(&mut h, &js, "f40000(");
}

/// Open, scroll, type in and close a big JSON file several times: memory must level off.
#[test]
#[ignore]
fn stress_big_json_repeatedly() {
    let d = tmpdir("stress-json");
    let json = d.join("data.json");
    {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&json).unwrap());
        writeln!(f, "[").unwrap();
        for i in 0..200_000 {
            writeln!(f, "  {{\"id\": {i}, \"title\": \"Note number {i}\", \"tags\": [\"a\", \"b\"], \"done\": {}}}{}", i % 2 == 0, if i < 199_999 { "," } else { "" }).unwrap();
        }
        writeln!(f, "]").unwrap();
    }
    let mut h = harness(&d);
    steps(&mut h, 3);
    println!("start rss {:.0} MB", rss_mb());
    for round in 1..=4 {
        h.state_mut().app.open_file(&json, true);
        steps(&mut h, 5);
        let parsed = rss_mb();
        for _ in 0..20 {
            h.key_press(Key::PageDown);
            h.step();
        }
        for _ in 0..10 {
            h.event(Event::Text("x".into()));
            h.step();
        }
        let typed = rss_mb();
        h.state_mut().app.buf_mut().unwrap().modified = false;
        h.state_mut().app.run(Command::CloseBuffer);
        steps(&mut h, 5);
        println!("round {round}: opened {parsed:.0} MB, after typing {typed:.0} MB, closed {:.0} MB, open files {}", rss_mb(), h.state().app.buffers.len());
    }
}
