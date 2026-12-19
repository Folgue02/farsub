//! Running tasks (see `crate::tasks`): the Run Task palette, Run Last Task, and the
//! terminal each task runs in.

use super::*;
use crate::tasks::Run;

impl App {
    /// The tasks for the current file's project (else the window's folder's).
    pub fn available_tasks(&self) -> Vec<Run> {
        let file = self.buf().and_then(|b| b.path.clone());
        let top = file
            .as_deref()
            .and_then(|f| self.project.folder_of(f))
            .map(|f| f.path.clone())
            .unwrap_or_else(|| self.base_dir());
        let start = file
            .as_deref()
            .and_then(Path::parent)
            .filter(|d| d.starts_with(&top))
            .map(Path::to_path_buf)
            .unwrap_or_else(|| top.clone());
        crate::tasks::detect(&self.config.tasks, &start, &top, file.as_deref())
    }

    pub(super) fn open_tasks_palette(&mut self) {
        let runs = self.available_tasks();
        if runs.is_empty() {
            return self.msg(
                "No tasks here: no pom.xml, build.gradle, Cargo.toml, package.json, pyproject.toml… in this file's folder or above",
            );
        }
        self.task_offer = runs;
        let mut p = Palette::new(Mode::Tasks, "");
        p.title = "Run Task".into();
        self.modal = Some(Modal::Palette(p));
        self.populate_palette();
    }

    pub(super) fn task_items(&self) -> (Vec<Item>, Option<usize>) {
        let items = self
            .task_offer
            .iter()
            .enumerate()
            .map(|(i, r)| Item {
                icon: None,
                label: r.label.clone(),
                detail: r.command_line(),
                action: Action::Task(i),
            })
            .collect();
        // The last task run starts selected, so Enter runs it again.
        let last = self.last_task.as_ref().and_then(|l| {
            self.task_offer
                .iter()
                .position(|r| r.label == l.label && r.cwd == l.cwd)
        });
        (items, last)
    }

    /// Run Last Task: the last one run (with the arguments it had), else the palette.
    pub(super) fn run_last_task(&mut self) {
        match self.last_task.clone() {
            Some(r) => self.run_task(r),
            None => self.open_tasks_palette(),
        }
    }

    /// Run a task in a terminal in the panel. Its previous run's terminal, if still open,
    /// is closed (and its program stopped) first.
    pub fn run_task(&mut self, run: Run) {
        let old: Vec<usize> = self
            .task_terms
            .iter()
            .filter(|(r, _)| r.label == run.label && r.cwd == run.cwd)
            .map(|(_, id)| *id)
            .collect();
        for id in old {
            self.close_terminal(id);
        }
        self.task_terms
            .retain(|(_, id)| self.terminals.iter().any(|t| t.id == *id));
        let argv = crate::tasks::argv(&run, self.config.editor.terminal_shell.as_deref());
        let id = self.next_term_id;
        self.next_term_id += 1;
        let title = format!("{} · {}", run.label, folder_name(&run.cwd));
        match crate::terminal::Terminal::spawn_program(
            id,
            &run.cwd,
            24,
            80,
            &argv,
            &run.env,
            &title,
            self.tx.clone(),
        ) {
            Ok(t) => {
                crate::log::info("tasks", format!("{}: {}", run.label, argv.join(" ")));
                self.terminals.push(t);
                self.task_terms.push((run.clone(), id));
                self.show_terminal(id);
                self.last_task = Some(run);
            }
            Err(e) => {
                crate::log::error("tasks", &e);
                self.msg(format!("Couldn't run {}: {e}", run.label));
            }
        }
    }

    /// The file a terminal link points at (cached: bare names are searched for).
    pub fn terminal_link_target(&mut self, cwd: &Path, file: &str) -> Option<PathBuf> {
        let key = (cwd.to_path_buf(), file.to_string());
        if let Some(hit) = self.link_cache.get(&key) {
            return hit.clone();
        }
        let roots: Vec<PathBuf> = self
            .project
            .folders
            .iter()
            .map(|f| f.path.clone())
            .collect();
        let found = crate::tasks::resolve(file, cwd, &roots);
        if self.link_cache.len() > 2000 {
            self.link_cache.clear();
        }
        self.link_cache.insert(key, found.clone());
        found
    }

    /// Cmd+click on a link in a terminal.
    pub fn open_terminal_link(&mut self, cwd: &Path, link: &crate::tasks::Link) {
        // Files change while a build runs: look again.
        self.link_cache
            .remove(&(cwd.to_path_buf(), link.file.clone()));
        match self.terminal_link_target(cwd, &link.file) {
            Some(p) => {
                self.push_jump();
                self.open_at(&p, link.line, link.col);
                self.focus = Focus::Editor;
            }
            None => self.msg(format!("{} not found", link.file)),
        }
    }
}

fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}
