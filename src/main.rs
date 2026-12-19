//! FarSub — a code editor with a keyboard-driven sidebar, projects,
//! syntax packages and LSP support.

// A GUI app on Windows: no console window opens with it. Started from a terminal, it
// attaches to that terminal's console so --help and the headless commands still print.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod brackets;
mod cli;
mod commands;
mod config;
mod editor;
mod editorconfig;
mod encoding;
mod fallback;
mod fileops;
mod fonts;
mod grammar_install;
mod grammars;
mod git;
mod gui;
mod highlight;
mod http;
mod indent;
mod tasks;
mod instance;
mod installer;
mod keymap;
mod keys;
mod lineedit;
mod log;
mod lsp;
mod menu;
#[cfg(target_os = "macos")]
mod native_menu;
mod packages;
mod palette;
mod proc;
mod paths;
mod pdf;
mod picker;
mod project;
mod schemas;
mod search;
mod terminal;
mod timers;
#[cfg(test)]
mod tests;
mod tree;
mod wakatime;
mod workspace;
mod wrap;

use std::io::Read;
use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    // FARSUB_DETACHED marks the background copy `detach` starts. Read it, then take it out
    // of the environment so nothing started from this window inherits it: `farsub FILE`
    // typed in the built-in terminal (or run by a task) must still reuse this window and
    // return to its shell.
    let detached = std::env::var_os("FARSUB_DETACHED").is_some();
    // SAFETY: the first thing main does, before any other thread exists.
    unsafe { std::env::remove_var("FARSUB_DETACHED") };
    #[cfg(windows)]
    attach_parent_console();
    let args = cli::Args::parse();
    // Panics end up in the console log (and the log file) as well as on stderr.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error("panic", info.to_string());
        default_hook(info);
    }));
    let mut config = match &args.config {
        Some(p) => config::Config::load_from(Some(p.clone())),
        None => config::Config::load(),
    };
    if let Some(d) = &args.data_dir {
        config.data_dir = Some(d.clone());
    }
    if let Some(code) = cli::run_headless(&args, &config) {
        return ExitCode::from(code as u8);
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let recent = project::Recent::load(config.data_dir.as_deref());
    let plan = match cli::plan(
        &args,
        &cwd,
        recent.last.as_ref(),
        config.editor.restore_session,
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("farsub: {e}");
            return ExitCode::from(2);
        }
    };
    let mut proj = match &plan.target {
        cli::Target::Project(f) => match project::Project::load(f) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("farsub: {e}");
                return ExitCode::from(2);
            }
        },
        cli::Target::Folders(fs) => project::Project::from_folders(fs.clone()),
    };
    let added = plan
        .add
        .iter()
        .fold(false, |any, f| proj.add_folder(f.clone()) || any);
    let stdin_text = match &args.stdin_file {
        Some(f) => {
            let t = std::fs::read_to_string(f).ok();
            // Only a file `detach` made: `--stdin-file` given another path must not
            // delete it.
            if paths::is_stdin_file(f) {
                let _ = std::fs::remove_file(f);
            }
            t
        }
        None => plan.stdin.then(|| {
            let mut s = String::new();
            let _ = std::io::stdin().read_to_string(&mut s);
            s
        }),
    };

    // Files only: open them in the window used last, if one is running.
    if !detached
        && cli::reuses_window(&args, &cwd)
        && let Some(d) = &config.data_dir
    {
        let req = instance::Request {
            files: (plan.files.iter())
                .map(|f| (f.path.clone(), f.line, f.col))
                .collect(),
            stdin: stdin_text.clone(),
        };
        if instance::send(d, &req) {
            return ExitCode::SUCCESS;
        }
    }

    // Don't block the shell: relaunch detached and return, unless --wait.
    if !args.wait && !detached {
        return detach(stdin_text.as_deref());
    }

    // macOS adds "Show Next Tab" / "Show Previous Tab" (Ctrl+Tab, Ctrl+Shift+Tab) to the
    // Window menu for its own window tabs, which takes those keys from the editor.
    #[cfg(target_os = "macos")]
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    }
    // Scan installed fonts in the background (Preferences › Select Font, `font_face`).
    fonts::warm_up();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([480.0, 320.0])
            .with_title("FarSub"),
        ..Default::default()
    };
    let res = eframe::run_native(
        "farsub",
        options,
        Box::new(move |cc| {
            let mut gui = gui::Gui::new(cc, proj, config);
            let app = &mut gui.app;
            if args.settings {
                app.settings_window = true;
                app.open_settings_here();
            }
            if args.keymap {
                app.settings_window = true;
                app.open_keymap_here();
            }
            if args.new_project {
                app.settings_window = true;
                app.open_new_project_here();
            }
            if let Some(f) = &args.edit_project {
                app.settings_window = true;
                app.open_project_here(f);
            }
            if plan.restore {
                app.restore_workspace();
            }
            if added && app.project.file.is_some() {
                // `--add` on a saved project updates its file, like Project › Add Folder.
                if let Some(f) = app.project.file.clone() {
                    let _ = app.project.save_as(&f);
                }
            }
            if !app.settings_window
                && let Some(d) = app.config.data_dir.clone()
            {
                let ctx = cc.egui_ctx.clone();
                gui.instance = instance::Instance::listen(&d, move || ctx.request_repaint());
            }
            let app = &mut gui.app;
            for f in &plan.files {
                app.open_at(&f.path, f.line, f.col);
            }
            if let Some(t) = &stdin_text {
                app.open_untitled(t);
            }
            Ok(Box::new(gui))
        }),
    );
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("farsub: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Print to the console of the terminal we were started from, if any (a GUI-subsystem
/// program has none of its own).
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // Fails harmlessly when started from Explorer (no parent console).
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Re-run this executable in the background with the same arguments and exit.
fn detach(stdin_text: Option<&str>) -> ExitCode {
    let exe = paths::own_exe();
    let mut args: Vec<std::ffi::OsString> = vec![];
    for a in std::env::args_os().skip(1) {
        if a == "-" {
            continue; // replaced by --stdin-file below
        }
        args.push(a);
    }
    if let Some(t) = stdin_text {
        match paths::write_stdin_file(t) {
            Ok(f) => {
                args.push("--stdin-file".into());
                args.push(f.into());
            }
            Err(e) => eprintln!("farsub: couldn't pass the piped text along ({e})"),
        }
    }
    if std::env::var_os("FARSUB_DRY_RUN").is_some() {
        println!(
            "would launch: {} {}",
            exe.display(),
            args.iter()
                .map(|a| a.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        );
        return ExitCode::SUCCESS;
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&args)
        .env("FARSUB_DETACHED", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Own process group: Ctrl+C in the shell or closing the terminal doesn't kill it.
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    match cmd.spawn() {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!(
                "farsub: couldn't start in the background ({e}); use --wait to run in the foreground"
            );
            ExitCode::FAILURE
        }
    }
}
