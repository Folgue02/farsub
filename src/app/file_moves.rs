//! Renaming and moving files from the sidebar, with the language servers' help.
//!
//! Before a move, every running server that asked for it (`workspace.fileOperations`) is sent
//! `workspace/willRenameFiles` and answers with the edits the move needs (a Java package line
//! and imports, TypeScript import paths, a Rust `mod` line). If there are any, the user
//! chooses: move and update, just move, or cancel. After the move, servers get
//! `workspace/didRenameFiles`. Nothing here is specific to a language.
//!
//! A destination folder that doesn't exist yet is created first and announced with
//! `workspace/didChangeWatchedFiles`, a moment before asking: servers (jdtls) only plan a
//! move into a folder they know. If the user cancels, those folders are removed again.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use lsp_types as lt;
use serde_json::{Value, json};

use super::*;
use crate::fileops;
use crate::lsp::{Pending, path_to_uri, uri_to_path};

/// How long to wait for the servers before moving anyway.
const WAIT: Duration = Duration::from_secs(5);
/// How long servers get to notice newly created destination folders.
const SETTLE: Duration = Duration::from_secs(1);

/// A move waiting for the servers' answers or the user's choice.
pub struct FileMove {
    /// (from, to) pairs, all moved together.
    pub moves: Vec<(PathBuf, PathBuf)>,
    /// What to select in the sidebar afterwards and say in the status bar.
    pub reveal: Option<PathBuf>,
    pub done_msg: String,
    /// Requests still unanswered: (client, request id).
    waiting: Vec<(usize, i64)>,
    edits: Vec<lt::WorkspaceEdit>,
    /// When the servers were (or, while `to_ask` is set, will be) asked.
    asked: Instant,
    /// Servers still to ask, once the new folders have settled.
    to_ask: Vec<usize>,
    /// Destination folders created for the move, deepest first.
    created: Vec<PathBuf>,
}

impl App {
    /// Move files and folders (`from` → `to`, every `to` free), asking the language servers
    /// first what else has to change.
    pub(super) fn move_files(
        &mut self,
        moves: Vec<(PathBuf, PathBuf)>,
        reveal: Option<PathBuf>,
        done_msg: String,
    ) {
        if let Some(m) = &self.file_move {
            let asking = !m.waiting.is_empty() || !m.to_ask.is_empty();
            if asking {
                return self.msg("Still waiting for the language server about the last move");
            }
            // Its question was closed some other way: that move is cancelled.
            if !matches!(&self.modal, Some(Modal::Confirm(c)) if matches!(c.kind, ConfirmKind::MoveFiles))
            {
                self.answer_move(None);
            }
        }
        let to_ask: Vec<usize> = self
            .lsp
            .clients
            .iter()
            .filter(|(_, c)| {
                moves
                    .iter()
                    .any(|(from, _)| c.wants_file_op("willRename", from, from.is_dir()))
            })
            .map(|(&cid, _)| cid)
            .collect();
        // Folders the move needs that don't exist yet.
        let mut created = vec![];
        if !to_ask.is_empty() {
            for (_, to) in &moves {
                let mut d = to.parent();
                let mut missing = vec![];
                while let Some(p) = d
                    && !p.exists()
                {
                    missing.push(p.to_path_buf());
                    d = p.parent();
                }
                if let Some(top) = missing.first()
                    && std::fs::create_dir_all(top).is_ok()
                {
                    created.extend(missing);
                }
            }
        }
        let settle = !created.is_empty();
        if settle {
            let changes: Vec<Value> = created
                .iter()
                .rev()
                .map(|d| json!({"uri": path_to_uri(d), "type": 1}))
                .collect();
            for cid in &to_ask {
                if let Some(c) = self.lsp.clients.get_mut(cid) {
                    c.notify(
                        "workspace/didChangeWatchedFiles",
                        json!({ "changes": changes }),
                    );
                }
            }
        }
        let ask = !to_ask.is_empty();
        self.file_move = Some(FileMove {
            moves,
            reveal,
            done_msg,
            waiting: vec![],
            edits: vec![],
            asked: Instant::now() + if settle { SETTLE } else { Duration::ZERO },
            to_ask,
            created,
        });
        if !ask {
            self.finish_move_question(false);
        } else if !settle {
            self.ask_servers();
        }
    }

    /// Send willRenameFiles to the servers that want it.
    fn ask_servers(&mut self) {
        let Some(m) = &mut self.file_move else {
            return;
        };
        let params = files_param(&m.moves);
        for cid in std::mem::take(&mut m.to_ask) {
            if let Some(c) = self.lsp.clients.get_mut(&cid) {
                let id = c.request(
                    "workspace/willRenameFiles",
                    params.clone(),
                    Pending::WillRename,
                );
                m.waiting.push((cid, id));
            }
        }
        m.asked = Instant::now();
        if m.waiting.is_empty() {
            self.finish_move_question(false);
        } else {
            self.msg("Asking the language server what else changes…");
        }
    }

    /// A server's answer to willRenameFiles (`None`: it failed or had nothing).
    pub(super) fn will_rename_answer(&mut self, cid: usize, req: i64, result: Option<Value>) {
        let Some(m) = &mut self.file_move else {
            return;
        };
        let before = m.waiting.len();
        m.waiting.retain(|w| *w != (cid, req));
        if m.waiting.len() == before {
            return;
        }
        if let Some(Ok(Some(e))) = result.map(serde_json::from_value::<Option<lt::WorkspaceEdit>>) {
            m.edits.push(e);
        }
        if m.waiting.is_empty() {
            self.finish_move_question(false);
        }
    }

    /// Called every frame: stop waiting for servers that take too long.
    pub(super) fn file_move_tick(&mut self) -> bool {
        match &self.file_move {
            Some(m) if !m.to_ask.is_empty() => {
                if Instant::now() >= m.asked {
                    self.ask_servers();
                    return true;
                }
                false
            }
            Some(m) if !m.waiting.is_empty() && m.asked.elapsed() >= WAIT => {
                self.finish_move_question(true);
                true
            }
            _ => false,
        }
    }

    /// All answers are in (or the wait ran out): move right away, or ask the user.
    fn finish_move_question(&mut self, timed_out: bool) {
        let Some(m) = &mut self.file_move else {
            return;
        };
        m.waiting.clear();
        let files = edited_files(&m.edits);
        if files.is_empty() {
            self.apply_move(false);
            if timed_out {
                self.msg("Moved — the language server didn't answer in time, so references weren't updated");
            }
            return;
        }
        let name = match m.moves.as_slice() {
            [(from, _)] => from
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            all => format!("{} items", all.len()),
        };
        let n = files.len();
        self.modal = Some(Modal::Confirm(Confirm {
            message: format!(
                "Moving {name} changes code in {n} file{}. Update {}?",
                if n == 1 { "" } else { "s" },
                if n == 1 { "it" } else { "them" }
            ),
            kind: ConfirmKind::MoveFiles,
        }));
    }

    /// The user's choice: `Some(true)` move and update, `Some(false)` just move, `None` cancel.
    pub(super) fn answer_move(&mut self, choice: Option<bool>) {
        match choice {
            Some(update) => self.apply_move(update),
            None => {
                if let Some(m) = self.file_move.take() {
                    for d in &m.created {
                        let _ = std::fs::remove_dir(d);
                    }
                    if !m.created.is_empty() {
                        self.refresh_tree();
                    }
                }
                self.msg("Move cancelled");
            }
        }
    }

    fn apply_move(&mut self, update: bool) {
        let Some(m) = self.file_move.take() else {
            return;
        };
        // The edits name the files where they are now: apply them before moving.
        let mut edits = 0;
        if update {
            for e in m.edits {
                edits += self.apply_workspace_edit(e).0;
            }
        }
        let mut moved = vec![];
        for (from, to) in &m.moves {
            if let Some(dir) = to.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match fileops::move_path(from, to) {
                Ok(()) => {
                    self.rebind_paths(from, to);
                    moved.push((from.clone(), to.clone()));
                }
                Err(e) => self.msg(format!("Rename failed: {e}")),
            }
        }
        if !moved.is_empty() {
            let params = files_param(&moved);
            for c in self.lsp.clients.values_mut() {
                if moved
                    .iter()
                    .any(|(_, to)| c.wants_file_op("didRename", to, to.is_dir()))
                {
                    c.notify("workspace/didRenameFiles", params.clone());
                }
            }
        }
        self.refresh_tree();
        if let Some(p) = &m.reveal {
            self.tree.reveal(p);
        }
        if moved.len() == m.moves.len() {
            if edits > 0 {
                self.msg(format!(
                    "{} — updated {edits} reference(s); save to keep",
                    m.done_msg
                ));
            } else {
                self.msg(m.done_msg);
            }
        }
    }
}

fn files_param(moves: &[(PathBuf, PathBuf)]) -> Value {
    let files: Vec<Value> = moves
        .iter()
        .map(|(a, b)| json!({"oldUri": path_to_uri(a), "newUri": path_to_uri(b)}))
        .collect();
    json!({ "files": files })
}

/// The files a set of workspace edits would change.
fn edited_files(edits: &[lt::WorkspaceEdit]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    let mut add = |u: &lt::Uri| {
        if let Some(p) = uri_to_path(u.as_str())
            && !out.contains(&p)
        {
            out.push(p);
        }
    };
    for e in edits {
        if let Some(ch) = &e.changes {
            for (u, v) in ch {
                if !v.is_empty() {
                    add(u);
                }
            }
        }
        match &e.document_changes {
            Some(lt::DocumentChanges::Edits(v)) => v
                .iter()
                .filter(|t| !t.edits.is_empty())
                .for_each(|t| add(&t.text_document.uri)),
            Some(lt::DocumentChanges::Operations(ops)) => {
                for op in ops {
                    match op {
                        lt::DocumentChangeOperation::Edit(t) if !t.edits.is_empty() => {
                            add(&t.text_document.uri)
                        }
                        lt::DocumentChangeOperation::Op(lt::ResourceOp::Create(c)) => add(&c.uri),
                        lt::DocumentChangeOperation::Op(lt::ResourceOp::Rename(r)) => {
                            add(&r.old_uri)
                        }
                        lt::DocumentChangeOperation::Op(lt::ResourceOp::Delete(d)) => add(&d.uri),
                        _ => {}
                    }
                }
            }
            None => {}
        }
    }
    out
}
