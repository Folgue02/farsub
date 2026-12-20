//! App: LSP plumbing.

use super::*;

impl App {
    // ===================================================================== LSP plumbing

    /// The first configured server for a language that is installed or on PATH.
    pub(super) fn pick_server(
        &self,
        lang: &crate::config::LanguageConfig,
    ) -> Option<(crate::config::ServerConfig, PathBuf)> {
        let data = self.config.data_dir.as_deref();
        lang.servers
            .iter()
            .filter_map(|n| self.config.server(n))
            .find_map(|s| installer::resolve(data, s).map(|bin| (s.clone(), bin)))
    }

    /// Taplo (the TOML server) gets FarSub's schemas for its own files, so they're checked
    /// and their keys complete with explanations; and, where the project root has no Taplo
    /// config of its own, FarSub's, so `.farsub-project` files are checked at all.
    fn with_schemas(
        &self,
        mut server: crate::config::ServerConfig,
        lang: &crate::config::LanguageConfig,
        file: &Path,
    ) -> crate::config::ServerConfig {
        if server.name != "taplo" {
            return server;
        }
        // The same root the client is started for (`Manager::client_for`).
        let mut markers = server.root_markers.clone();
        markers.extend(lang.roots.iter().cloned());
        let root = crate::lsp::find_root(file, &markers);
        let taplo_config = crate::schemas::taplo_config(&self.config, &root);
        let defaults = [
            (self.defaults_settings_path(), "settings.json"),
            (self.defaults_keymap_path(), "keymap.json"),
        ];
        let assoc = crate::schemas::associations(&self.config, &defaults);
        let Ok(toml::Value::Table(assoc)) = toml::Value::try_from(assoc) else {
            return server;
        };
        let mut settings = match server.settings.take() {
            Some(toml::Value::Table(t)) => t,
            _ => toml::Table::new(),
        };
        let table = |t: &mut toml::Table, k: &str| -> toml::Table {
            match t.remove(k) {
                Some(toml::Value::Table(x)) => x,
                _ => toml::Table::new(),
            }
        };
        let mut ebt = table(&mut settings, "evenBetterToml");
        let mut schema = table(&mut ebt, "schema");
        let mut own = table(&mut schema, "associations");
        // The user's own associations win.
        for (k, v) in assoc {
            own.entry(k).or_insert(v);
        }
        schema.insert("associations".into(), own.into());
        ebt.insert("schema".into(), schema.into());
        // `taplo.configFile.path`, unless the user's server settings already set one.
        if let Some(path) = taplo_config {
            let mut taplo = table(&mut ebt, "taplo");
            let mut file = table(&mut taplo, "configFile");
            if !file.contains_key("path") {
                file.insert("path".into(), path.display().to_string().into());
                file.entry("enabled").or_insert(true.into());
            }
            taplo.insert("configFile".into(), file.into());
            ebt.insert("taplo".into(), taplo.into());
        }
        settings.insert("evenBetterToml".into(), ebt.into());
        server.settings = Some(settings.into());
        server
    }

    /// `lsp_disabled` turns this file's language servers off: in the settings (the
    /// project's `[settings]` or your own) or in the project folder it's in.
    pub(super) fn lsp_disabled_for(&self, path: &std::path::Path, lang: &str) -> bool {
        let hit = |list: &[String]| list.iter().any(|l| l == "*" || l == lang);
        hit(&self.config.editor.lsp_disabled)
            || self.project.folder_of(path).is_some_and(|f| hit(&f.def.lsp_disabled))
    }

    pub(super) fn lsp_open(&mut self, i: usize) {
        let b = &self.buffers[i];
        let (Some(path), Some(lang)) = (b.path.clone(), b.lang.clone()) else {
            return;
        };
        let Some(cfg) = self.config.language(&lang).cloned() else {
            return;
        };
        if cfg.servers.is_empty() || self.lsp_disabled_for(&path, &lang) {
            return;
        }
        let Some((server, bin)) = self.pick_server(&cfg) else {
            if self.lsp_warned.insert(lang.clone()) {
                let installable: Vec<String> = cfg
                    .servers
                    .iter()
                    .filter(|n| {
                        self.config
                            .server(n)
                            .is_some_and(|s| s.install.as_ref().is_some_and(|i| i.supported_here()))
                    })
                    .cloned()
                    .collect();
                if installable.is_empty() {
                    let cmds: Vec<String> = cfg
                        .servers
                        .iter()
                        .filter_map(|n| self.config.server(n))
                        .map(|s| s.command.clone())
                        .collect();
                    self.msg(format!(
                        "No {lang} language server found (install {})",
                        cmds.join(" or ")
                    ));
                } else {
                    // Servers are only installed when asked for (Tools › Language
                    // Servers), never just because a file was opened.
                    self.msg(format!(
                        "No {lang} language server installed — Tools › Language Servers can install {}",
                        installable.join(", ")
                    ));
                }
            }
            return;
        };
        // Managed installs expose their folder as ${install_dir} to the server config.
        let install_dir = self
            .config
            .data_dir
            .as_deref()
            .filter(|d| installer::installed_bin(d, &server).as_ref() == Some(&bin))
            .map(|d| installer::server_dir(d, &server.name));
        let server = self.with_schemas(server, &cfg, &path);
        match self
            .lsp
            .client_for(&cfg, &server, &bin, install_dir.as_deref(), &path)
        {
            Ok(cid) => {
                let b = &mut self.buffers[i];
                b.lsp_client = Some(cid);
                b.lsp_dirty = false;
                b.lsp_changes.clear();
                b.lsp_full = false;
                let text = b.text();
                let version = b.version;
                if let Some(c) = self.lsp.clients.get_mut(&cid) {
                    c.notify(
                        "textDocument/didOpen",
                        json!({"textDocument": {"uri": path_to_uri(&path), "languageId": cfg.language_id(),
                               "version": version, "text": text}}),
                    );
                }
            }
            Err(e) => {
                if self.lsp_warned.insert(lang) {
                    self.msg(format!("LSP: {e}"));
                }
            }
        }
    }

    /// Push full-document changes for every buffer edited since the last sync.
    pub fn sync_lsp(&mut self) {
        for b in &mut self.buffers {
            if !b.lsp_dirty {
                continue;
            }
            b.lsp_dirty = false;
            let changes = std::mem::take(&mut b.lsp_changes);
            let full = std::mem::replace(&mut b.lsp_full, false);
            let (Some(cid), Some(path)) = (b.lsp_client, &b.path) else {
                continue;
            };
            let Some(c) = self.lsp.clients.get_mut(&cid) else {
                continue;
            };
            // Incremental sync sends only the edited ranges instead of the whole file.
            let content: Vec<Value> = if c.ready && c.sync_kind == 2 && !full {
                changes
                    .into_iter()
                    .map(|(a, z, text)| {
                        json!({"range": {"start": {"line": a.line, "character": a.col},
                                         "end": {"line": z.line, "character": z.col}},
                               "text": text})
                    })
                    .collect()
            } else {
                vec![json!({"text": b.text()})]
            };
            c.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": path_to_uri(path), "version": b.version},
                       "contentChanges": content}),
            );
        }
    }

    pub(super) fn lsp_position_request(
        &mut self,
        method: &str,
        extra: Value,
        p: Pending,
        cap: &str,
    ) -> bool {
        let Some(at) = self.buf().map(|b| b.cursor) else {
            return false;
        };
        self.lsp_request_at(method, extra, p, cap, at, true)
    }

    /// Like `lsp_position_request` at an explicit position; `loud` reports missing servers.
    pub(super) fn lsp_request_at(
        &mut self,
        method: &str,
        extra: Value,
        p: Pending,
        cap: &str,
        at: Pos,
        loud: bool,
    ) -> bool {
        self.sync_lsp();
        let Some(b) = self.buf() else { return false };
        let (Some(cid), Some(path)) = (b.lsp_client, b.path.clone()) else {
            if loud {
                self.msg("No language server for this file");
            }
            return false;
        };
        let at = b.clamp(at);
        let pos = to_lsp(&b.lines[at.line], at);
        let Some(c) = self.lsp.clients.get_mut(&cid) else {
            return false;
        };
        if c.ready && !c.has_cap(cap) {
            if loud {
                let name = c.cmd.clone();
                self.msg(format!("{name} does not support {method}"));
            }
            return false;
        }
        let mut params = json!({"textDocument": {"uri": path_to_uri(&path)}, "position": pos});
        if let (Some(o), Some(e)) = (params.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        c.request(method, params, p);
        true
    }

    pub(super) fn request_completion(&mut self) {
        let Some(b) = self.buf() else { return };
        let (id, pos) = (b.id, b.cursor);
        self.comp_seq += 1;
        let seq = self.comp_seq;
        self.lsp_position_request(
            "textDocument/completion",
            json!({"context": {"triggerKind": 1}}),
            Pending::Completion { buf: id, pos, seq },
            "completionProvider",
        );
    }

    pub(super) fn request_doc_symbols(&mut self) -> bool {
        self.sync_lsp();
        let Some(b) = self.buf() else { return false };
        let (Some(cid), Some(path)) = (b.lsp_client, b.path.clone()) else {
            return false;
        };
        let id = b.id;
        let Some(c) = self.lsp.clients.get_mut(&cid) else {
            return false;
        };
        if c.ready && !c.has_cap("documentSymbolProvider") {
            return false;
        }
        c.request(
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": path_to_uri(&path)}}),
            Pending::DocSymbols { buf: id },
        );
        true
    }

    pub(super) fn request_workspace_symbols(&mut self) {
        let cid = self.buf().and_then(|b| b.lsp_client).or_else(|| {
            self.lsp
                .clients
                .iter()
                .find(|(_, c)| c.alive)
                .map(|(k, _)| *k)
        });
        let Some(query) = self.palette().map(|p| p.needle().to_string()) else {
            return;
        };
        let Some(cid) = cid else {
            if let Some(p) = self.palette() {
                p.title = "Project symbols — no language server running".into();
            }
            return;
        };
        let Some(c) = self.lsp.clients.get_mut(&cid) else {
            return;
        };
        let id = c.request(
            "workspace/symbol",
            json!({"query": query}),
            Pending::WorkspaceSymbols,
        );
        if let Some(p) = self.palette() {
            p.ws_request = Some(id);
            p.loading = true;
        }
    }

    pub(super) fn on_lsp(&mut self, cid: usize, msg: Value) {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).map(String::from);
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match (id, method) {
            (Some(id), Some(m)) => self.on_server_request(cid, id, &m, params),
            (None, Some(m)) => self.on_notification(cid, &m, params),
            (Some(id), None) => {
                let Some(c) = self.lsp.clients.get_mut(&cid) else {
                    return;
                };
                let Some(n) = id.as_i64() else { return };
                let Some(pending) = c.pending.remove(&n) else {
                    return;
                };
                if let Some(err) = msg.get("error") {
                    let m = err
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("error");
                    if matches!(pending, Pending::Initialize) {
                        // The server refused to start: mark it failed instead of "starting…" forever.
                        let m = m.to_string();
                        if let Some(c) = self.lsp.clients.get_mut(&cid) {
                            c.init_error = Some(m.clone());
                            let name = c.server.clone();
                            c.shutdown();
                            crate::log::error(
                                &format!("lsp:{name}"),
                                format!("initialize failed: {m}"),
                            );
                            self.msg(format!("{name} failed to start: {m}"));
                        }
                        return;
                    }
                    crate::log::warn("lsp", format!("request failed: {m}"));
                    if matches!(pending, Pending::WillRename) {
                        return self.will_rename_answer(cid, n, None);
                    }
                    if let Pending::Format { buf, save: true } = pending {
                        // Formatting failed: save the file as it is.
                        return self.save_after_format(buf);
                    }
                    if !matches!(
                        pending,
                        Pending::Completion { .. }
                            | Pending::WorkspaceSymbols
                            | Pending::SignatureHelp { manual: false, .. }
                    ) {
                        self.msg(format!("LSP: {m}"));
                    }
                    return;
                }
                let result = msg.get("result").cloned().unwrap_or(Value::Null);
                self.on_response(cid, n, pending, result);
            }
            _ => {}
        }
    }

    pub(super) fn on_server_request(&mut self, cid: usize, id: Value, method: &str, params: Value) {
        let result = match method {
            "workspace/configuration" => {
                let items = params
                    .get("items")
                    .and_then(|i| i.as_array())
                    .cloned()
                    .unwrap_or_default();
                let c = self.lsp.clients.get(&cid);
                Value::Array(
                    items
                        .iter()
                        .map(|it| {
                            let section = it.get("section").and_then(|s| s.as_str());
                            c.map(|c| c.setting(section)).unwrap_or(Value::Null)
                        })
                        .collect(),
                )
            }
            "workspace/applyEdit" => {
                if let Some(edit) = params.get("edit").cloned()
                    && let Ok(e) = serde_json::from_value::<lt::WorkspaceEdit>(edit)
                {
                    self.apply_workspace_edit(e);
                }
                json!({"applied": true})
            }
            "workspace/workspaceFolders" => {
                let root = self
                    .lsp
                    .clients
                    .get(&cid)
                    .map(|c| c.root.clone())
                    .unwrap_or_default();
                json!([{"uri": path_to_uri(&root), "name": root.file_name().unwrap_or_default().to_string_lossy()}])
            }
            _ => Value::Null,
        };
        if let Some(c) = self.lsp.clients.get_mut(&cid) {
            c.respond(id, result);
        }
    }

    pub(super) fn on_notification(&mut self, cid: usize, method: &str, params: Value) {
        match method {
            // Taplo found a document's schema (its settings arrive after the file was
            // opened) but doesn't check it again on its own: send the text again.
            "taplo/didChangeSchemaAssociation" => {
                let path = (params.get("documentUri").and_then(|u| u.as_str()))
                    .and_then(uri_to_path);
                for b in &mut self.buffers {
                    if b.lsp_client == Some(cid) && path.is_some() && b.path == path {
                        b.lsp_dirty = true;
                        b.lsp_full = true;
                    }
                }
                self.sync_lsp();
            }
            "textDocument/publishDiagnostics" => {
                let Ok(p) = serde_json::from_value::<lt::PublishDiagnosticsParams>(params) else {
                    return;
                };
                let Some(path) = uri_to_path(p.uri.as_str()) else {
                    return;
                };
                let buf = self.buffers.iter().find(|b| b.path.as_ref() == Some(&path));
                let conv = |l: u32, c: u32| match buf {
                    Some(b) => from_lsp(&b.lines, l, c),
                    None => Pos::new(l as usize, c as usize),
                };
                let ds = p
                    .diagnostics
                    .into_iter()
                    .map(|d| Diag {
                        raw: serde_json::to_value(&d).unwrap_or_default(),
                        start: conv(d.range.start.line, d.range.start.character),
                        end: conv(d.range.end.line, d.range.end.character),
                        severity: d.severity.map(|s| kind_num(&s) as u8).unwrap_or(1),
                        message: match d.source {
                            Some(s) => format!("{s}: {}", d.message),
                            None => d.message,
                        },
                    })
                    .collect();
                self.diagnostics.insert(path, ds);
            }
            "window/showMessage" | "window/logMessage" => {
                if let Some(m) = params.get("message").and_then(|m| m.as_str()) {
                    let t = params.get("type").and_then(|t| t.as_i64()).unwrap_or(3);
                    let src = format!(
                        "lsp:{}",
                        self.lsp
                            .clients
                            .get(&cid)
                            .map(|c| c.server.as_str())
                            .unwrap_or("?")
                    );
                    let level = match t {
                        1 => crate::log::Level::Error,
                        2 => crate::log::Level::Warn,
                        3 => crate::log::Level::Info,
                        _ => crate::log::Level::Debug,
                    };
                    crate::log::push(level, &src, m);
                    if method == "window/showMessage" && t <= 2 {
                        self.set_status(format!("LSP: {m}"));
                    }
                }
            }
            "$/progress" => {
                let Some(c) = self.lsp.clients.get_mut(&cid) else {
                    return;
                };
                let v = params.get("value").cloned().unwrap_or(Value::Null);
                match v.get("kind").and_then(|k| k.as_str()) {
                    Some("begin") | Some("report") => {
                        let title = v.get("title").and_then(|t| t.as_str()).map(String::from);
                        let m = v.get("message").and_then(|t| t.as_str()).unwrap_or("");
                        let prev = c.progress.clone().unwrap_or_default();
                        let t = title
                            .unwrap_or_else(|| prev.split(':').next().unwrap_or("").to_string());
                        c.progress = Some(if m.is_empty() { t } else { format!("{t}: {m}") });
                    }
                    Some("end") => c.progress = None,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_response(&mut self, cid: usize, req_id: i64, pending: Pending, result: Value) {
        match pending {
            Pending::Initialize => {
                let caps = result.get("capabilities").cloned().unwrap_or(Value::Null);
                if let Some(c) = self.lsp.clients.get_mut(&cid) {
                    c.on_initialized(caps);
                }
            }
            Pending::Completion { buf, pos, seq } => {
                if seq != self.comp_seq {
                    return;
                }
                let Some(bi) = self.buf_index(buf) else {
                    return;
                };
                if bi != self.cur || self.focus != Focus::Editor || self.modal.is_some() {
                    return;
                }
                let b = &self.buffers[bi];
                // The cursor left the word it was asked for (a space, `)`, another
                // line…): too late.
                if b.cursor.line != pos.line
                    || b.cursor < pos.min(b.word_start(pos))
                    || b.word_start(b.cursor) != b.word_start(pos)
                {
                    return;
                }
                let Ok(resp) = serde_json::from_value::<lt::CompletionResponse>(result) else {
                    return;
                };
                let (list, incomplete) = match resp {
                    lt::CompletionResponse::Array(a) => (a, false),
                    lt::CompletionResponse::List(l) => (l.items, l.is_incomplete),
                };
                let items: Vec<CompItem> = list
                    .into_iter()
                    .take(2000)
                    .map(|it| {
                        let raw = serde_json::to_value(&it).ok();
                        let snippet = it.insert_text_format == Some(lt::InsertTextFormat::SNIPPET);
                        let (text, start) = match &it.text_edit {
                            Some(lt::CompletionTextEdit::Edit(e)) => (
                                e.new_text.clone(),
                                Some(from_lsp(
                                    &b.lines,
                                    e.range.start.line,
                                    e.range.start.character,
                                )),
                            ),
                            Some(lt::CompletionTextEdit::InsertAndReplace(e)) => (
                                e.new_text.clone(),
                                Some(from_lsp(
                                    &b.lines,
                                    e.insert.start.line,
                                    e.insert.start.character,
                                )),
                            ),
                            None => (
                                it.insert_text.clone().unwrap_or_else(|| it.label.clone()),
                                None,
                            ),
                        };
                        let insert = if snippet { strip_snippet(&text) } else { text };
                        let additional = it
                            .additional_text_edits
                            .unwrap_or_default()
                            .into_iter()
                            .map(|e| {
                                (
                                    from_lsp(&b.lines, e.range.start.line, e.range.start.character),
                                    from_lsp(&b.lines, e.range.end.line, e.range.end.character),
                                    e.new_text,
                                )
                            })
                            .collect();
                        CompItem {
                            filter: it.filter_text.clone().unwrap_or_else(|| it.label.clone()),
                            sort: it.sort_text.clone().unwrap_or_else(|| it.label.clone()),
                            kind: it.kind.map(|k| completion_kind(kind_num(&k))).unwrap_or(""),
                            label_detail: it
                                .label_details
                                .as_ref()
                                .and_then(|l| l.detail.clone())
                                .unwrap_or_default(),
                            description: it
                                .label_details
                                .as_ref()
                                .and_then(|l| l.description.clone())
                                .unwrap_or_default(),
                            detail: it.detail.unwrap_or_default(),
                            doc: doc_text(it.documentation),
                            label: it.label,
                            insert,
                            edit_start: start,
                            additional,
                            adjust_indent: it.insert_text_mode
                                != Some(lt::InsertTextMode::AS_IS),
                            raw,
                            resolved: false,
                        }
                    })
                    .collect();
                // Nothing for this word: an open list stays (hidden) so deleting asks
                // again; nothing opens otherwise.
                if items.is_empty() && !self.completion.as_ref().is_some_and(|c| c.buf_id == buf) {
                    return;
                }
                let start = b.word_start(b.cursor);
                self.completion = Some(Completion {
                    buf_id: buf,
                    start,
                    items,
                    shown: vec![],
                    sel: None,
                    incomplete,
                    asked: pos,
                });
                self.comp_refilter();
            }
            Pending::Hover { buf, pos, mouse } => {
                let Some(bi) = self.buf_index(buf) else {
                    return;
                };
                if mouse {
                    // Only if the pointer is still on the same word.
                    let still = self.hover_track.as_ref().is_some_and(|t| {
                        t.buf == buf && t.pos >= t.word.0 && pos >= t.word.0 && pos <= t.word.1
                    });
                    if bi != self.cur || !still {
                        return;
                    }
                } else if bi != self.cur || self.buffers[bi].cursor != pos {
                    return;
                }
                let diags = self.diagnostics_at(pos);
                let h = serde_json::from_value::<Option<lt::Hover>>(result)
                    .ok()
                    .flatten();
                let Some(h) = h else {
                    if mouse {
                        if !diags.is_empty() {
                            self.hover = Some(Hover {
                                parts: vec![],
                                diagnostics: diags,
                                anchor: Some(pos),
                            });
                        }
                        return;
                    }
                    return self.msg("No hover info");
                };
                // Code given with its language is a code block of that language.
                let ms = |m: lt::MarkedString| match m {
                    lt::MarkedString::String(s) => s,
                    lt::MarkedString::LanguageString(l) => {
                        format!("```{}\n{}\n```", l.language, l.value)
                    }
                };
                let text = match h.contents {
                    lt::HoverContents::Scalar(m) => ms(m),
                    // (A blank line before the rule: under a line of text it would make
                    // that line a heading.)
                    lt::HoverContents::Array(a) => {
                        a.into_iter().map(ms).collect::<Vec<_>>().join("\n\n---\n\n")
                    }
                    lt::HoverContents::Markup(m) => m.value,
                };
                let parts = self.hover_parts(&text);
                if parts.is_empty() && diags.is_empty() {
                    if !mouse {
                        self.msg("No hover info");
                    }
                    return;
                }
                self.hover = Some(Hover {
                    parts,
                    diagnostics: diags,
                    anchor: mouse.then_some(pos),
                });
            }
            Pending::Definition | Pending::References => {
                // A definition outside the files (a class in a library jar): ask the server
                // for its text, if its server file says how.
                if matches!(pending, Pending::Definition)
                    && let [(uri, line, character)] = location_uris(&result).as_slice()
                    && let Some(method) = self.contents_method(cid, uri)
                {
                    if let Some(i) = self.buffers.iter().position(|b| b.source_uri.as_ref() == Some(uri)) {
                        return self.show_contents_at(i, *line, *character);
                    }
                    if let Some(c) = self.lsp.clients.get_mut(&cid) {
                        c.request(
                            &method,
                            json!({ "uri": uri }),
                            Pending::Contents { uri: uri.clone(), line: *line, character: *character },
                        );
                    }
                    return;
                }
                let locs = parse_locations(result);
                if locs.is_empty() {
                    return self.msg("No results");
                }
                let is_def = matches!(pending, Pending::Definition);
                if is_def && locs.len() == 1 {
                    let (path, l, c) = locs[0].clone();
                    let pos = self.lsp_pos_for(&path, l, c);
                    self.goto_location(&path, Some(pos));
                    return;
                }
                let items: Vec<Item> = locs
                    .into_iter()
                    .map(|(path, l, c)| {
                        let pos = self.lsp_pos_for(&path, l, c);
                        let preview = self.line_text(&path, pos.line);
                        let rel = self.rel_path(&path);
                        Item {
                            icon: None,
                            label: format!("{rel}:{}", pos.line + 1),
                            detail: preview.trim().chars().take(80).collect(),
                            action: Action::Open(path, Some(pos)),
                        }
                    })
                    .collect();
                let mut p = Palette::new(Mode::Locations, "");
                p.title = format!(
                    "{} {}",
                    items.len(),
                    if is_def { "definitions" } else { "references" }
                );
                p.set_items(items);
                self.modal = Some(Modal::Palette(p));
            }
            Pending::DocSymbols { buf } => {
                let Some(Modal::Palette(p)) = &self.modal else {
                    return;
                };
                if p.mode != Mode::Symbols {
                    return;
                }
                let Some(bi) = self.buf_index(buf) else {
                    return;
                };
                let Ok(Some(resp)) =
                    serde_json::from_value::<Option<lt::DocumentSymbolResponse>>(result)
                else {
                    if let Some(p) = self.palette() {
                        p.loading = false;
                    }
                    return;
                };
                let lines = &self.buffers[bi].lines;
                // Each symbol with its whole range (for finding the one the cursor is in).
                let mut found: Vec<(Item, (Pos, Pos))> = vec![];
                let range = |r: &lt::Range| {
                    (
                        from_lsp(lines, r.start.line, r.start.character),
                        from_lsp(lines, r.end.line, r.end.character),
                    )
                };
                match resp {
                    lt::DocumentSymbolResponse::Flat(v) => {
                        for s in v {
                            let rg = range(&s.location.range);
                            found.push((
                                Item {
                                    icon: Some(kind_name(kind_num(&s.kind))),
                                    label: s.name,
                                    detail: format!(
                                        "{} {}",
                                        kind_name(kind_num(&s.kind)),
                                        s.container_name.unwrap_or_default()
                                    ),
                                    action: Action::Goto(rg.0),
                                },
                                rg,
                            ));
                        }
                    }
                    lt::DocumentSymbolResponse::Nested(v) => {
                        fn walk(
                            v: Vec<lt::DocumentSymbol>,
                            depth: usize,
                            lines: &[String],
                            out: &mut Vec<(Item, (Pos, Pos))>,
                        ) {
                            for s in v {
                                let r = s.selection_range.start;
                                let full = (
                                    from_lsp(lines, s.range.start.line, s.range.start.character),
                                    from_lsp(lines, s.range.end.line, s.range.end.character),
                                );
                                out.push((
                                    Item {
                                        icon: Some(kind_name(kind_num(&s.kind))),
                                        label: format!("{}{}", "  ".repeat(depth), s.name),
                                        // Only the name and its kind (no signature).
                                        detail: kind_name(kind_num(&s.kind)).to_string(),
                                        action: Action::Goto(from_lsp(lines, r.line, r.character)),
                                    },
                                    full,
                                ));
                                if let Some(ch) = s.children {
                                    walk(ch, depth + 1, lines, out);
                                }
                            }
                        }
                        walk(v, 0, lines, &mut found);
                    }
                }
                found.sort_by_key(|(i, _)| match i.action {
                    Action::Goto(p) => p,
                    _ => Pos::default(),
                });
                let (items, ranges): (Vec<Item>, Vec<(Pos, Pos)>) = found.into_iter().unzip();
                // Where the cursor was when Go to Symbol opened.
                let cur = (self.palette().and_then(|p| p.origin))
                    .map(|(_, c, _)| c)
                    .unwrap_or(self.buffers[bi].cursor);
                let sel = symbol_at(&items, cur, &ranges);
                let mut typed = false;
                if let Some(p) = self.palette() {
                    p.loading = false;
                    p.set_items(items);
                    if let Some(i) = sel {
                        p.preselect(i);
                    }
                    typed = !p.needle().is_empty();
                }
                // Previewing the symbol the cursor is already in would only move it.
                if typed {
                    self.palette_preview();
                }
            }
            Pending::WorkspaceSymbols => {
                let Some(p) = self.palette() else { return };
                if p.mode != Mode::WorkspaceSymbols || p.ws_request != Some(req_id) {
                    return;
                }
                let Ok(Some(resp)) =
                    serde_json::from_value::<Option<lt::WorkspaceSymbolResponse>>(result)
                else {
                    p.loading = false;
                    return;
                };
                let mut raw: Vec<(String, &'static str, PathBuf, u32, u32)> = vec![];
                match resp {
                    lt::WorkspaceSymbolResponse::Flat(v) => {
                        for s in v {
                            if let Some(path) = uri_to_path(s.location.uri.as_str()) {
                                let r = s.location.range.start;
                                raw.push((
                                    s.name,
                                    kind_name(kind_num(&s.kind)),
                                    path,
                                    r.line,
                                    r.character,
                                ));
                            }
                        }
                    }
                    lt::WorkspaceSymbolResponse::Nested(v) => {
                        for s in v {
                            let (uri, r) = match s.location {
                                lt::OneOf::Left(l) => (l.uri, l.range.start),
                                lt::OneOf::Right(w) => (w.uri, lt::Position::default()),
                            };
                            if let Some(path) = uri_to_path(uri.as_str()) {
                                raw.push((
                                    s.name,
                                    kind_name(kind_num(&s.kind)),
                                    path,
                                    r.line,
                                    r.character,
                                ));
                            }
                        }
                    }
                }
                let items: Vec<Item> = raw
                    .into_iter()
                    .map(|(name, kind, path, l, c)| {
                        let pos = self.lsp_pos_for(&path, l, c);
                        let rel = self.rel_path(&path);
                        Item {
                            icon: Some(kind),
                            label: name,
                            detail: format!("{kind}  {rel}:{}", pos.line + 1),
                            action: Action::Open(path, Some(pos)),
                        }
                    })
                    .collect();
                if let Some(p) = self.palette() {
                    p.loading = false;
                    p.set_items(items);
                }
            }
            Pending::Rename => match serde_json::from_value::<Option<lt::WorkspaceEdit>>(result) {
                Ok(Some(e)) => {
                    let (n, f) = self.apply_workspace_edit(e);
                    self.msg(format!(
                        "Renamed: {n} edit(s) in {f} file(s) — save to keep"
                    ));
                }
                _ => self.msg("Rename failed"),
            },
            Pending::Format { buf, save } => {
                let Some(bi) = self.buf_index(buf) else {
                    return;
                };
                let Ok(Some(edits)) = serde_json::from_value::<Option<Vec<lt::TextEdit>>>(result)
                else {
                    if save {
                        self.save_after_format(buf);
                    }
                    return;
                };
                let b = &mut self.buffers[bi];
                let es = edits
                    .into_iter()
                    .map(|e| {
                        (
                            from_lsp(&b.lines, e.range.start.line, e.range.start.character),
                            from_lsp(&b.lines, e.range.end.line, e.range.end.character),
                            e.new_text,
                        )
                    })
                    .collect::<Vec<_>>();
                let n = es.len();
                b.apply_edits(es);
                if save {
                    return self.save_after_format(buf);
                }
                self.msg(if n == 0 {
                    "Already formatted".to_string()
                } else {
                    format!("Formatted ({n} edits)")
                });
            }
            Pending::CodeActions { buf } => {
                let mut list: Vec<Value> = result
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|a| a.get("disabled").is_none())
                    .collect();
                // The server's preferred fix first.
                list.sort_by_key(|a| !a.get("isPreferred").and_then(Value::as_bool).unwrap_or(false));
                let mut items: Vec<Item> = list
                    .iter()
                    .enumerate()
                    .map(|(i, a)| Item {
                        icon: None,
                        label: a
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("(untitled)")
                            .to_string(),
                        detail: a
                            .get("kind")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        action: Action::CodeAction(i),
                    })
                    .collect();
                self.code_actions = list.into_iter().map(|a| (cid, buf, a)).collect();
                items.extend(self.editor_actions(cid));
                self.show_code_actions(items);
            }
            Pending::CompletionResolve { buf, idx, label } => {
                let Ok(it) = serde_json::from_value::<lt::CompletionItem>(result) else {
                    return;
                };
                let Some(c) = self.completion.as_mut().filter(|c| c.buf_id == buf) else {
                    return;
                };
                let Some(item) = c.items.get_mut(idx).filter(|i| i.label == label) else {
                    return;
                };
                if let Some(d) = it.detail.filter(|d| !d.is_empty()) {
                    item.detail = d;
                }
                let doc = doc_text(it.documentation);
                if !doc.is_empty() {
                    item.doc = doc;
                }
                if let Some(l) = it.label_details {
                    if let Some(d) = l.detail {
                        item.label_detail = d;
                    }
                    if let Some(d) = l.description {
                        item.description = d;
                    }
                }
            }
            Pending::ResolveAction { buf } => {
                if result.is_object() {
                    self.apply_code_action(cid, buf, result, false);
                }
            }
            Pending::SignatureHelp {
                buf,
                pos,
                open,
                manual,
                update,
            } => {
                if !update || self.signature.is_some() {
                    self.on_signature_help(buf, pos, open, manual, result);
                }
            }
            Pending::Contents { uri, line, character } => {
                let text = match &result {
                    Value::String(s) => s.clone(),
                    v => v
                        .get("text")
                        .or_else(|| v.get("content"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                };
                if text.is_empty() {
                    return self.msg("The language server has no source for that");
                }
                self.open_contents(cid, uri, &text, line, character);
            }
            Pending::WillRename => self.will_rename_answer(cid, req_id, Some(result)),
            Pending::Other => {}
        }
    }

    /// Ask the server to format the current file; with `save`, it's saved afterwards.
    /// False if there's no server that can format it.
    pub(super) fn request_format(&mut self, save: bool) -> bool {
        self.sync_lsp();
        let Some(b) = self.buf() else { return false };
        let (Some(cid), Some(path)) = (b.lsp_client, b.path.clone()) else {
            return false;
        };
        let id = b.id;
        let tab = b.indent_unit == "\t";
        let size = if tab { 4 } else { b.indent_unit.len() };
        let Some(c) = self.lsp.clients.get_mut(&cid) else {
            return false;
        };
        if !c.alive || (save && !(c.ready && c.has_cap("documentFormattingProvider"))) {
            return false;
        }
        c.request(
            "textDocument/formatting",
            json!({"textDocument": {"uri": path_to_uri(&path)},
                   "options": {"tabSize": size, "insertSpaces": !tab}}),
            Pending::Format { buf: id, save },
        );
        true
    }

    /// Format on save: the edits are in (or formatting failed), save the file now.
    pub(super) fn save_after_format(&mut self, buf: usize) {
        if !self.format_saving.contains(&buf) {
            return;
        }
        let Some(bi) = self.buf_index(buf) else {
            self.format_saving.remove(&buf);
            return;
        };
        let (cur, group) = (self.cur, self.group);
        self.cur = bi;
        self.group = self.buffers[bi].group;
        self.save_current();
        self.cur = cur;
        self.group = group;
    }

    /// Cmd+.: ask the server what it can do at the cursor (quick fixes for the
    /// diagnostics there, refactorings of the selection).
    pub(super) fn request_code_actions(&mut self) {
        self.sync_lsp();
        let Some(b) = self.buf() else { return };
        let (Some(cid), Some(path)) = (b.lsp_client, b.path.clone()) else {
            return self.msg("No language server for this file");
        };
        let (a, z) = b.selection().unwrap_or((b.cursor, b.cursor));
        let range = json!({"start": to_lsp(&b.lines[a.line], a), "end": to_lsp(&b.lines[z.line], z)});
        let id = b.id;
        let diags: Vec<Value> = self
            .diagnostics
            .get(&path)
            .map(|ds| {
                ds.iter()
                    .filter(|d| d.start.line <= z.line && d.end.line >= a.line)
                    .map(|d| d.raw.clone())
                    .collect()
            })
            .unwrap_or_default();
        let Some(c) = self.lsp.clients.get_mut(&cid) else {
            return;
        };
        if c.ready && !c.has_cap("codeActionProvider") {
            // Nothing to ask: just the editor's own actions.
            self.code_actions.clear();
            let items = self.editor_actions(cid);
            return self.show_code_actions(items);
        }
        c.request(
            "textDocument/codeAction",
            json!({"textDocument": {"uri": path_to_uri(&path)}, "range": range,
                   "context": {"diagnostics": diags, "triggerKind": 1}}),
            Pending::CodeActions { buf: id },
        );
    }

    /// After the server's actions, the editor's own for the symbol at the cursor (the ones
    /// this server can do), like VS Code's context menu: rename, go to definition, …
    fn editor_actions(&self, cid: usize) -> Vec<Item> {
        use crate::commands::Command::*;
        let c = self.lsp.clients.get(&cid);
        [
            (Rename, "renameProvider"),
            (GotoDefinition, "definitionProvider"),
            (FindReferences, "referencesProvider"),
            (Hover, "hoverProvider"),
            (Format, "documentFormattingProvider"),
        ]
        .into_iter()
        // Until the server says what it can do, offer them all.
        .filter(|(_, cap)| c.is_none_or(|c| !c.ready || c.has_cap(cap)))
        .map(|(cmd, _)| Item {
            icon: None,
            label: crate::commands::name(cmd)
                .trim_start_matches("LSP: ")
                .to_string(),
            detail: self.keymap.shortcut(cmd),
            action: Action::Command(cmd),
        })
        .collect()
    }

    fn show_code_actions(&mut self, items: Vec<Item>) {
        if items.is_empty() {
            return self.msg("No code actions here");
        }
        let mut p = Palette::new(Mode::CodeActions, "");
        p.title = match self.code_actions.len() {
            0 => "Actions".to_string(),
            1 => "1 code action".to_string(),
            n => format!("{n} code actions"),
        };
        p.set_items(items);
        self.modal = Some(Modal::Palette(p));
    }

    /// The code action picked from the list.
    pub(super) fn run_code_action(&mut self, i: usize) {
        let Some((cid, buf, a)) = self.code_actions.get(i).cloned() else {
            return;
        };
        self.code_actions.clear();
        self.apply_code_action(cid, buf, a, true);
    }

    /// Apply an action's edit and run its command. An action without its edit yet is
    /// resolved first (servers fill it in lazily).
    fn apply_code_action(&mut self, cid: usize, buf: usize, a: Value, may_resolve: bool) {
        let title = a.get("title").and_then(Value::as_str).unwrap_or("").to_string();
        // A bare Command: { title, command: "name", arguments }.
        if a.get("command").is_some_and(Value::is_string) {
            return self.execute_command(cid, &a);
        }
        if a.get("edit").is_none()
            && may_resolve
            && let Some(c) = self.lsp.clients.get_mut(&cid)
            && c.caps
                .pointer("/codeActionProvider/resolveProvider")
                .and_then(Value::as_bool)
                == Some(true)
        {
            c.request("codeAction/resolve", a, Pending::ResolveAction { buf });
            return;
        }
        let mut done = false;
        if let Some(edit) = a.get("edit").cloned()
            && let Ok(e) = serde_json::from_value::<lt::WorkspaceEdit>(edit)
        {
            self.apply_workspace_edit(e);
            done = true;
        }
        if let Some(cmd) = a.get("command").filter(|c| c.is_object()).cloned() {
            self.execute_command(cid, &cmd);
            done = true;
        }
        self.msg(if done {
            title.clone()
        } else {
            format!("{title}: the server sent nothing to apply")
        });
    }

    /// workspace/executeCommand; the server usually answers with workspace/applyEdit.
    fn execute_command(&mut self, cid: usize, cmd: &Value) {
        let Some(name) = cmd.get("command").and_then(Value::as_str) else {
            return;
        };
        let args = cmd.get("arguments").cloned().unwrap_or(json!([]));
        if let Some(c) = self.lsp.clients.get_mut(&cid) {
            c.request(
                "workspace/executeCommand",
                json!({"command": name, "arguments": args}),
                Pending::Other,
            );
        }
    }

    pub(super) fn lsp_pos_for(&self, path: &Path, l: u32, c: u32) -> Pos {
        if let Some(b) = self
            .buffers
            .iter()
            .find(|b| b.path.as_deref() == Some(path))
        {
            return from_lsp(&b.lines, l, c);
        }
        Pos::new(l as usize, c as usize)
    }

    pub(super) fn line_text(&self, path: &Path, line: usize) -> String {
        if let Some(b) = self
            .buffers
            .iter()
            .find(|b| b.path.as_deref() == Some(path))
        {
            return b.lines.get(line).cloned().unwrap_or_default();
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| s.lines().nth(line).map(String::from))
            .unwrap_or_default()
    }

    pub(super) fn rel_path(&self, path: &Path) -> String {
        self.rel(path)
    }

    /// Apply a workspace edit in order: text edits go into buffers (opened as needed and left
    /// unsaved), files are created, renamed (open tabs follow) or moved to the Trash.
    /// Returns (text edits, files touched).
    pub(super) fn apply_workspace_edit(&mut self, edit: lt::WorkspaceEdit) -> (usize, usize) {
        enum Step {
            Edit(PathBuf, Vec<lt::TextEdit>),
            Create(PathBuf, bool, bool),
            Rename(PathBuf, PathBuf, bool, bool),
            Delete(PathBuf),
        }
        let path = |u: &lt::Uri| uri_to_path(u.as_str());
        let mut steps = vec![];
        if let Some(changes) = edit.changes {
            for (uri, edits) in changes {
                if let Some(p) = path(&uri) {
                    steps.push(Step::Edit(p, edits));
                }
            }
        }
        let tde = |t: lt::TextDocumentEdit| {
            path(&t.text_document.uri).map(|p| {
                let edits = t
                    .edits
                    .into_iter()
                    .map(|e| match e {
                        lt::OneOf::Left(t) => t,
                        lt::OneOf::Right(a) => a.text_edit,
                    })
                    .collect();
                Step::Edit(p, edits)
            })
        };
        let flags = |o: Option<bool>, i: Option<bool>| (o.unwrap_or(false), i.unwrap_or(false));
        match edit.document_changes {
            Some(lt::DocumentChanges::Edits(v)) => steps.extend(v.into_iter().filter_map(tde)),
            Some(lt::DocumentChanges::Operations(ops)) => {
                for op in ops {
                    use lt::{DocumentChangeOperation as D, ResourceOp as R};
                    let step = match op {
                        D::Edit(t) => tde(t),
                        D::Op(R::Create(c)) => path(&c.uri).map(|p| {
                            let (o, i) = c
                                .options
                                .map_or((false, false), |o| flags(o.overwrite, o.ignore_if_exists));
                            Step::Create(p, o, i)
                        }),
                        D::Op(R::Rename(r)) => {
                            path(&r.old_uri).zip(path(&r.new_uri)).map(|(a, b)| {
                                let (o, i) = r.options.map_or((false, false), |o| {
                                    flags(o.overwrite, o.ignore_if_exists)
                                });
                                Step::Rename(a, b, o, i)
                            })
                        }
                        D::Op(R::Delete(d)) => path(&d.uri).map(Step::Delete),
                    };
                    steps.extend(step);
                }
            }
            None => {}
        }
        let (mut n, mut files) = (0, std::collections::HashSet::new());
        let (cur, focus, group) = (self.cur, self.focus, self.group);
        for step in steps {
            match step {
                Step::Edit(path, edits) => {
                    let Some(i) = self.open_file(&path, false) else {
                        continue;
                    };
                    files.insert(path);
                    let b = &mut self.buffers[i];
                    let es: Vec<_> = edits
                        .into_iter()
                        .map(|e| {
                            (
                                from_lsp(&b.lines, e.range.start.line, e.range.start.character),
                                from_lsp(&b.lines, e.range.end.line, e.range.end.character),
                                e.new_text,
                            )
                        })
                        .collect();
                    n += es.len();
                    b.apply_edits(es);
                }
                Step::Create(path, overwrite, ignore) => {
                    if path.exists() && (ignore || !overwrite) {
                        continue;
                    }
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match std::fs::write(&path, "") {
                        Ok(()) => {
                            files.insert(path);
                        }
                        Err(e) => self.msg(format!("Create {} failed: {e}", self.rel(&path))),
                    }
                }
                Step::Rename(from, to, overwrite, ignore) => {
                    if to.exists() && (ignore || !overwrite) {
                        if !ignore {
                            self.msg(format!("{} already exists", self.rel(&to)));
                        }
                        continue;
                    }
                    if let Some(dir) = to.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match crate::fileops::move_path(&from, &to) {
                        Ok(()) => {
                            self.rebind_paths(&from, &to);
                            files.remove(&from);
                            files.insert(to);
                        }
                        Err(e) => self.msg(format!("Rename {} failed: {e}", self.rel(&from))),
                    }
                }
                Step::Delete(path) => {
                    if let Err(e) = crate::fileops::trash(std::slice::from_ref(&path)) {
                        self.msg(format!("Delete {} failed: {e}", self.rel(&path)));
                    } else {
                        files.insert(path);
                    }
                }
            }
        }
        self.refresh_tree();
        self.cur = cur.min(self.buffers.len().saturating_sub(1));
        self.group = group;
        self.focus = focus;
        (n, files.len())
    }

    pub fn lsp_status(&self) -> String {
        let Some(b) = self.buf() else {
            return String::new();
        };
        match b.lsp_client.and_then(|c| self.lsp.clients.get(&c)) {
            Some(c) if !c.alive => format!("{} (dead)", c.server),
            Some(c) if !c.ready => format!("{} starting…", c.server),
            Some(c) => match &c.progress {
                Some(p) => format!("{} · {}", c.server, p.chars().take(40).collect::<String>()),
                None => c.server.clone(),
            },
            None => String::new(),
        }
    }

    pub(super) fn close_lsp_doc(&mut self, i: usize) {
        let b = &mut self.buffers[i];
        if let (Some(cid), Some(path)) = (b.lsp_client.take(), &b.path)
            && let Some(c) = self.lsp.clients.get_mut(&cid)
        {
            c.notify(
                "textDocument/didClose",
                json!({"textDocument": {"uri": path_to_uri(path)}}),
            );
        }
    }

    /// The request that gets the text of `uri` from client `cid`'s server, if `uri` isn't a
    /// file and the server's file names one for its scheme.
    fn contents_method(&self, cid: usize, uri: &str) -> Option<String> {
        let (scheme, _) = uri.split_once(':')?;
        if scheme == "file" {
            return None;
        }
        let c = self.lsp.clients.get(&cid)?;
        self.config.server(&c.server)?.contents.get(scheme).cloned()
    }

    /// Show what the server sent for `uri` in a read-only tab, at (line, character).
    fn open_contents(&mut self, cid: usize, uri: String, text: &str, line: u32, character: u32) {
        let name = uri
            .split(['?', '#'])
            .next()
            .unwrap_or(&uri)
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("source")
            .replace("%24", "$");
        // Highlighted as the server's language.
        let ext = self
            .lsp
            .clients
            .get(&cid)
            .and_then(|c| self.config.languages.iter().find(|l| l.name == c.lang))
            .and_then(|l| l.extensions.first().cloned())
            .unwrap_or_default();
        let (syntax, grammar) = self.syntax_for(Some(Path::new(&format!("x.{ext}"))), "");
        let id = self.next_buf_id;
        self.next_buf_id += 1;
        let mut b = Buffer::from_text(id, None, text, crate::highlight::HlCache::new(String::new()));
        b.read_only = true;
        b.title = Some(name);
        b.source_uri = Some(uri);
        b.hl.reset(syntax, grammar);
        self.push_jump();
        let i = self.push_buffer(b);
        self.show_contents_at(i, line, character);
    }

    fn show_contents_at(&mut self, i: usize, line: u32, character: u32) {
        self.push_jump();
        let pg = self.page;
        let b = &mut self.buffers[i];
        let pos = from_lsp(&b.lines, line, character);
        b.goto(pos);
        center(b, pg);
        self.set_cur(i);
        self.focus = Focus::Editor;
    }
}

/// A completion item's documentation as Markdown (plain text is kept as it is).
fn doc_text(d: Option<lt::Documentation>) -> String {
    match d {
        Some(lt::Documentation::String(s)) => s,
        Some(lt::Documentation::MarkupContent(m)) => m.value,
        None => String::new(),
    }
}
