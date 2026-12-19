//! `.http` request files: find the request under the caret, fill in its variables, send
//! it, and format the response for the response tab. See docs/spec/http-files.md.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

/// Bodies larger than this aren't shown.
const MAX_BODY: u64 = 50 * 1024 * 1024;

const METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// The text after `###`, if any.
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

impl Request {
    /// "POST /notes": the method and the URL's path, for titles and messages.
    pub fn label(&self) -> String {
        let path = url::Url::parse(&self.url)
            .map(|u| {
                let mut p = u.path().to_string();
                if let Some(q) = u.query() {
                    p.push('?');
                    p.push_str(q);
                }
                p
            })
            .unwrap_or_else(|_| self.url.clone());
        format!("{} {path}", self.method)
    }
}

fn is_separator(l: &str) -> bool {
    l.trim_start().starts_with("###")
}

fn is_comment(l: &str) -> bool {
    let t = l.trim_start();
    (t.starts_with('#') && !t.starts_with("###")) || t.starts_with("//")
}

/// `@name = value`
fn variable(l: &str) -> Option<(&str, &str)> {
    let t = l.trim().strip_prefix('@')?;
    let (name, value) = t.split_once('=')?;
    let name = name.trim();
    (!name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "_-.".contains(c)))
    .then(|| (name, value.trim()))
}

/// Replace `{{name}}` and `{{$env NAME}}`.
fn expand(
    s: &str,
    vars: &HashMap<String, String>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else {
            out.push_str(&rest[i..]);
            return Ok(out);
        };
        let key = after[..j].trim();
        let value = if let Some(name) = key.strip_prefix("$env") {
            let name = name.trim();
            env(name).ok_or_else(|| format!("environment variable {name} isn't set"))?
        } else {
            vars.get(key)
                .cloned()
                .ok_or_else(|| format!("variable {{{{{key}}}}} isn't defined"))?
        };
        out.push_str(&value);
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The request whose block holds line `at` (0-based). `dir` is the `.http` file's folder,
/// for `< file` bodies; `env` reads environment variables.
pub fn request_at(
    lines: &[String],
    at: usize,
    dir: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Request, String> {
    let at = at.min(lines.len().saturating_sub(1));
    // The block: from the separator at or above `at` to the next one.
    let start = (0..=at).rev().find(|&i| is_separator(&lines[i]));
    let end = (at + 1..lines.len())
        .find(|&i| is_separator(&lines[i]))
        .unwrap_or(lines.len());
    let name = start
        .map(|s| {
            lines[s]
                .trim_start()
                .trim_start_matches('#')
                .trim()
                .to_string()
        })
        .filter(|n| !n.is_empty());
    let first = start.map_or(0, |s| s + 1);
    // Variables from the top of the file down to the request line.
    let mut vars: HashMap<String, String> = HashMap::new();
    let define = |vars: &mut HashMap<String, String>, l: &str| -> Result<(), String> {
        if let Some((n, v)) = variable(l) {
            let v = expand(v, vars, env)?;
            vars.insert(n.to_string(), v);
        }
        Ok(())
    };
    for l in &lines[..first] {
        define(&mut vars, l)?;
    }
    let mut i = first;
    while i < end {
        let l = &lines[i];
        if l.trim().is_empty() || is_comment(l) {
            i += 1;
        } else if variable(l).is_some() {
            define(&mut vars, l)?;
            i += 1;
        } else {
            break;
        }
    }
    if i >= end {
        return Err(
            "No request here: write a request line such as GET http://localhost:8080/".into(),
        );
    }
    // METHOD URL [HTTP/1.1]: the URL is the rest of the line, as `{{$env NAME}}` has a
    // space in it.
    let line = lines[i].trim();
    let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let (method, url) = if METHODS.contains(&first.to_ascii_uppercase().as_str()) {
        (first.to_ascii_uppercase(), rest.trim())
    } else {
        ("GET".to_string(), line)
    };
    let url = match url.rsplit_once(char::is_whitespace) {
        Some((u, v)) if v.starts_with("HTTP/") => u.trim_end(),
        _ => url,
    };
    if url.is_empty() {
        return Err(format!("Line {}: {method} needs a URL", i + 1));
    }
    let url = expand(url, &vars, env)?;
    i += 1;
    let mut headers = vec![];
    while i < end && !lines[i].trim().is_empty() {
        let l = &lines[i];
        if !is_comment(l) {
            let (n, v) = l.split_once(':').ok_or_else(|| {
                format!(
                    "Line {}: expected a header (Name: value) or a blank line before the body",
                    i + 1
                )
            })?;
            headers.push((n.trim().to_string(), expand(v.trim(), &vars, env)?));
        }
        i += 1;
    }
    let mut body: Vec<&str> = lines[(i + 1).min(end)..end]
        .iter()
        .map(String::as_str)
        .collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    let body = match body.as_slice() {
        [] => None,
        [one] if one.trim_start().starts_with("< ") => {
            let rel = one.trim_start()[2..].trim();
            let p = dir.map(|d| d.join(rel)).unwrap_or_else(|| rel.into());
            Some(std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        b => Some(expand(&b.join("\n"), &vars, env)?),
    };
    Ok(Request {
        name,
        method,
        url,
        headers,
        body,
    })
}

/// What came back: a response, or why there was none.
pub enum Outcome {
    Response {
        status_line: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        /// The body was cut at MAX_BODY.
        cut: bool,
    },
    Failed(String),
}

/// Send a request (blocking). Returns the outcome and how long it took.
pub fn send(req: &Request) -> (Outcome, Duration) {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .redirects(5)
        .build();
    let mut r = agent.request(&req.method, &req.url);
    if !req
        .headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("user-agent"))
    {
        r = r.set("User-Agent", "farsub");
    }
    for (n, v) in &req.headers {
        r = r.set(n, v);
    }
    let t = Instant::now();
    let res = match &req.body {
        Some(b) => r.send_string(b),
        None => r.call(),
    };
    let resp = match res {
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => resp,
        Err(ureq::Error::Transport(e)) => return (Outcome::Failed(e.to_string()), t.elapsed()),
    };
    // Some servers (Tomcat, so Spring Boot) send no reason phrase: use the standard one.
    let reason = match resp.status_text().trim() {
        "" => reason(resp.status()),
        r => r,
    };
    let status_line = format!("{} {} {reason}", resp.http_version(), resp.status())
        .trim_end()
        .to_string();
    let headers = resp
        .headers_names()
        .into_iter()
        .flat_map(|n| {
            resp.all(&n)
                .into_iter()
                .map(|v| (n.clone(), v.to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut body = vec![];
    let read = resp.into_reader().take(MAX_BODY + 1).read_to_end(&mut body);
    let elapsed = t.elapsed();
    if let Err(e) = read {
        return (
            Outcome::Failed(format!("reading the response: {e}")),
            elapsed,
        );
    }
    let cut = body.len() as u64 > MAX_BODY;
    body.truncate(MAX_BODY as usize);
    (
        Outcome::Response {
            status_line,
            headers,
            body,
            cut,
        },
        elapsed,
    )
}

/// The response tab's text.
pub fn format(req: &Request, outcome: &Outcome, took: Duration) -> String {
    let ms = took.as_millis();
    match outcome {
        Outcome::Failed(e) => format!("{} {}\n\nNo response ({ms} ms): {e}\n", req.method, req.url),
        Outcome::Response {
            status_line,
            headers,
            body,
            cut,
        } => {
            let mut out = format!("{status_line}  ({ms} ms, {})\n", size(body.len()));
            for (n, v) in headers {
                out.push_str(&format!("{n}: {v}\n"));
            }
            out.push('\n');
            if *cut {
                out.push_str(&format!(
                    "(larger than {} MB, not shown)\n",
                    MAX_BODY / 1024 / 1024
                ));
                return out;
            }
            if body.is_empty() {
                return out;
            }
            match crate::encoding::decode(body) {
                None => out.push_str(&format!("(binary, {} bytes)\n", body.len())),
                Some((text, _)) => {
                    let json = headers.iter().any(|(n, v)| {
                        n.eq_ignore_ascii_case("content-type")
                            && v.to_ascii_lowercase().contains("json")
                    }) || text.trim_start().starts_with(['{', '[']);
                    match json.then(|| pretty_json(&text)).flatten() {
                        Some(p) => out.push_str(&p),
                        None => out.push_str(&text.replace("\r\n", "\n")),
                    }
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            out
        }
    }
}

/// The standard reason phrase for a status code.
fn reason(code: u16) -> &'static str {
    match code {
        100 => "Continue",
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

fn size(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / 1024.0 / 1024.0)
    }
}

/// Valid JSON, indented two spaces per level with keys in their original order (serde_json
/// would sort them). `None` if it isn't JSON.
pub fn pretty_json(s: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(s).ok()?;
    let mut out = String::with_capacity(s.len() * 2);
    let mut depth = 0usize;
    let mut chars = s.trim().chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push('"');
                while let Some(c) = chars.next() {
                    out.push(c);
                    if c == '\\' {
                        if let Some(n) = chars.next() {
                            out.push(n);
                        }
                    } else if c == '"' {
                        break;
                    }
                }
            }
            '{' | '[' => {
                // Skip whitespace to see whether it's empty: {} and [] stay on one line.
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                let close = if c == '{' { '}' } else { ']' };
                if chars.peek() == Some(&close) {
                    chars.next();
                    out.push(c);
                    out.push(close);
                } else {
                    out.push(c);
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out.push('\n');
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    const FILE: &str = "\
@host = http://localhost:8080
@notes = {{host}}/notes

### List notes
# a comment
GET {{notes}}?q=first

### Create a note
POST {{notes}} HTTP/1.1
Content-Type: application/json
// a header comment
Accept: */*

{\"title\": \"first\",
 \"body\": \"x\"}


###
{{host}}/actuator/health
";

    #[test]
    fn finds_the_request_under_the_caret() {
        let l = lines(FILE);
        // Anywhere in the first block, the separator line included.
        for at in [3, 4, 5, 6] {
            let r = request_at(&l, at, None, &no_env).unwrap();
            assert_eq!(r.name.as_deref(), Some("List notes"));
            assert_eq!(
                (r.method.as_str(), r.url.as_str()),
                ("GET", "http://localhost:8080/notes?q=first")
            );
            assert_eq!(r.body, None);
            assert_eq!(r.label(), "GET /notes?q=first");
        }
        let r = request_at(&l, 12, None, &no_env).unwrap();
        assert_eq!(r.name.as_deref(), Some("Create a note"));
        assert_eq!(r.method, "POST");
        assert_eq!(r.url, "http://localhost:8080/notes");
        assert_eq!(
            r.headers,
            [
                ("Content-Type".to_string(), "application/json".to_string()),
                ("Accept".into(), "*/*".into())
            ]
        );
        assert_eq!(
            r.body.as_deref(),
            Some("{\"title\": \"first\",\n \"body\": \"x\"}"),
            "trailing blank lines dropped"
        );
        // No name, no method: GET.
        let r = request_at(&l, 18, None, &no_env).unwrap();
        assert_eq!(
            (r.name, r.method.as_str(), r.url.as_str()),
            (None, "GET", "http://localhost:8080/actuator/health")
        );
    }

    #[test]
    fn variables_env_and_errors() {
        let l = lines("@a = 1\n@b = {{a}}2\nGET http://x/{{b}}/{{$env TOKEN}}\n");
        let env = |n: &str| (n == "TOKEN").then(|| "t0k".to_string());
        assert_eq!(
            request_at(&l, 2, None, &env).unwrap().url,
            "http://x/12/t0k"
        );
        let e = request_at(&l, 2, None, &no_env).unwrap_err();
        assert!(e.contains("TOKEN"), "{e}");
        let l = lines("GET http://x/{{nope}}");
        assert!(
            request_at(&l, 0, None, &no_env)
                .unwrap_err()
                .contains("{{nope}}")
        );
        // A later definition replaces an earlier one.
        let l = lines("@a = 1\n###\nGET http://x/{{a}}\n###\n@a = 2\nGET http://x/{{a}}");
        assert_eq!(request_at(&l, 2, None, &no_env).unwrap().url, "http://x/1");
        assert_eq!(request_at(&l, 5, None, &no_env).unwrap().url, "http://x/2");
        // Empty blocks and bad headers.
        let l = lines("### nothing\n# just a comment\n");
        assert!(
            request_at(&l, 1, None, &no_env)
                .unwrap_err()
                .starts_with("No request here")
        );
        let l = lines("POST http://x\nnot a header\n");
        assert!(
            request_at(&l, 0, None, &no_env)
                .unwrap_err()
                .contains("Line 2")
        );
        let l = lines("POST\n");
        assert!(
            request_at(&l, 0, None, &no_env)
                .unwrap_err()
                .contains("needs a URL")
        );
        // Lowercase methods are fine.
        assert_eq!(
            request_at(&lines("delete http://x/1"), 0, None, &no_env)
                .unwrap()
                .method,
            "DELETE"
        );
    }

    #[test]
    fn body_from_a_file() {
        let d = std::env::temp_dir().join(format!("farsub-http-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("note.json"), "{\"title\": \"from file\"}").unwrap();
        let l = lines("POST http://x/notes\nContent-Type: application/json\n\n< ./note.json\n");
        let r = request_at(&l, 0, Some(&d), &no_env).unwrap();
        assert_eq!(r.body.as_deref(), Some("{\"title\": \"from file\"}"));
        let l = lines("POST http://x/notes\n\n< missing.json\n");
        assert!(
            request_at(&l, 0, Some(&d), &no_env)
                .unwrap_err()
                .contains("missing.json")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn json_is_indented_in_its_own_key_order() {
        let p = pretty_json(r#"{"z":1,"a":[1,2,{}],"s":"x, y: {z}","e":[],"q":"\"}"}"#).unwrap();
        assert_eq!(
            p,
            "{\n  \"z\": 1,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"s\": \"x, y: {z}\",\n  \"e\": [],\n  \"q\": \"\\\"}\"\n}\n"
        );
        assert_eq!(pretty_json("not json"), None);
        assert_eq!(pretty_json("[ ]").unwrap(), "[]\n");
    }

    #[test]
    fn response_text() {
        let req = Request {
            name: None,
            method: "POST".into(),
            url: "http://h/notes".into(),
            headers: vec![],
            body: None,
        };
        let ok = Outcome::Response {
            status_line: "HTTP/1.1 201 Created".into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: br#"{"id":1}"#.to_vec(),
            cut: false,
        };
        assert_eq!(
            format(&req, &ok, Duration::from_millis(38)),
            "HTTP/1.1 201 Created  (38 ms, 8 B)\nContent-Type: application/json\n\n{\n  \"id\": 1\n}\n"
        );
        let bin = Outcome::Response {
            status_line: "HTTP/1.1 200 OK".into(),
            headers: vec![],
            body: vec![0, 1, 2],
            cut: false,
        };
        assert!(format(&req, &bin, Duration::ZERO).ends_with("(binary, 3 bytes)\n"));
        let failed = Outcome::Failed("Connection refused".into());
        assert_eq!(
            format(&req, &failed, Duration::from_millis(2)),
            "POST http://h/notes\n\nNo response (2 ms): Connection refused\n"
        );
    }

    /// By hand: send every request in the file FARSUB_HTTP_FILE names and print the
    /// responses (`cargo test send_every_request -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn send_every_request() {
        let path =
            std::path::PathBuf::from(std::env::var("FARSUB_HTTP_FILE").expect("FARSUB_HTTP_FILE"));
        let l = lines(&std::fs::read_to_string(&path).unwrap());
        for (i, _) in l.iter().enumerate().filter(|(_, l)| l.starts_with("###")) {
            let r = match request_at(&l, i, path.parent(), &|n| std::env::var(n).ok()) {
                Ok(r) => r,
                Err(e) => {
                    println!("=== {}\n(not sent) {e}\n", l[i]);
                    continue;
                }
            };
            let (out, took) = send(&r);
            println!(
                "=== {} ({})\n{}",
                r.name.as_deref().unwrap_or(""),
                r.label(),
                format(&r, &out, took)
            );
        }
    }

    /// The bundled HTTP syntax colours requests and responses: (text, its innermost scope).
    #[test]
    fn syntax_scopes() {
        use syntect::parsing::{ParseState, ScopeStack};
        let ss = crate::fallback::syntaxes();
        let syn = ss.find_syntax_by_name("HTTP").expect("bundled HTTP syntax");
        let mut ps = ParseState::new(syn);
        let mut stack = ScopeStack::new();
        let mut seen: Vec<(String, String)> = vec![];
        let text = "### Create\n@host = http://h\nPOST {{host}}/notes HTTP/1.1\nContent-Type: application/json\n\n{\"id\": 1, \"ok\": true}\nHTTP/1.1 404 Not Found  (3 ms, 0 B)\n";
        for line in text.split_inclusive('\n') {
            let ops = ps.parse_line(line, ss).unwrap();
            let mut at = 0;
            for (i, op) in ops
                .iter()
                .chain([&(line.len(), syntect::parsing::ScopeStackOp::Noop)])
            {
                if *i > at {
                    let scope = stack
                        .as_slice()
                        .last()
                        .map(|s| s.build_string())
                        .unwrap_or_default();
                    seen.push((line[at..*i].trim().to_string(), scope));
                    at = *i;
                }
                stack.apply(op).unwrap();
            }
        }
        let scope_of = |t: &str| {
            seen.iter()
                .find(|(s, _)| s == t)
                .map(|(_, sc)| sc.as_str())
                .unwrap_or_else(|| panic!("no token {t:?} in {seen:?}"))
        };
        assert!(scope_of("### Create").starts_with("markup.heading"));
        assert!(scope_of("host").starts_with("variable.parameter"));
        assert!(scope_of("http://h").starts_with("string.unquoted.value"));
        assert!(scope_of("POST").starts_with("keyword.other.method"));
        assert!(scope_of("/notes").starts_with("markup.underline.link"));
        assert!(scope_of("Content-Type").starts_with("entity.name.tag"));
        assert!(scope_of("\"id\"").starts_with("string.quoted.double.key"));
        assert!(scope_of("true").starts_with("constant.language"));
        assert!(scope_of("404").starts_with("constant.numeric.status"));
        assert!(scope_of("(3 ms, 0 B)").starts_with("comment"));
    }

    /// Against a real server on this machine: a request, its body and headers arrive,
    /// and a 404 is shown like any response.
    #[test]
    fn sends_to_a_local_server() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut seen = vec![];
            for (status, body) in [("201 Created", r#"{"id":7,"title":"t"}"#), ("404", "")] {
                let (mut s, _) = listener.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                let mut len = 0;
                loop {
                    let mut l = String::new();
                    r.read_line(&mut l).unwrap();
                    if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if l == "\r\n" {
                        break;
                    }
                    head.push_str(&l);
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                seen.push((head, String::from_utf8(b).unwrap()));
                write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            seen
        });
        let l = lines(&format!(
            "@h = http://127.0.0.1:{port}\n###\nPOST {{{{h}}}}/notes\nContent-Type: application/json\nX-Test: yes\n\n{{\"title\": \"t\"}}\n###\nGET {{{{h}}}}/notes/99\n"
        ));
        let r = request_at(&l, 2, None, &no_env).unwrap();
        let (out, took) = send(&r);
        let text = format(&r, &out, took);
        assert!(text.starts_with("HTTP/1.1 201 Created  ("), "{text}");
        assert!(
            text.ends_with("{\n  \"id\": 7,\n  \"title\": \"t\"\n}\n"),
            "{text}"
        );
        let r = request_at(&l, 7, None, &no_env).unwrap();
        let (out, took) = send(&r);
        assert!(format(&r, &out, took).starts_with("HTTP/1.1 404 Not Found"));
        let seen = server.join().unwrap();
        assert!(
            seen[0].0.starts_with("POST /notes HTTP/1.1"),
            "{:?}",
            seen[0]
        );
        assert!(
            seen[0].0.contains("X-Test: yes")
                || seen[0].0.to_ascii_lowercase().contains("x-test: yes")
        );
        assert_eq!(seen[0].1, "{\"title\": \"t\"}");
        assert!(seen[1].0.starts_with("GET /notes/99"));
        // Nobody listening: the error is shown.
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = dead.local_addr().unwrap().port();
        drop(dead);
        let r = request_at(
            &lines(&format!("GET http://127.0.0.1:{port}/")),
            0,
            None,
            &no_env,
        )
        .unwrap();
        let (out, took) = send(&r);
        assert!(
            format(&r, &out, took).contains("No response"),
            "connection refused"
        );
    }
}
