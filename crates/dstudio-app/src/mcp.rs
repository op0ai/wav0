//! Control wav0 Studio from AI apps over the Model Context Protocol (spec 023), and connect a
//! hyperjam to it in one step (spec 032, [Controller::mcp_connect_hyperjam]).
//!
//! Two halves in one executable:
//!
//! * **Relay** (`device-studio mcp`): what an AI app such as Claude Desktop starts. It speaks MCP
//!   (JSON-RPC 2.0, one message per line) on stdin/stdout, answers `initialize` and `tools/list`
//!   itself, and forwards each `tools/call` to the running app. It opens no window.
//!   `device-studio mcp --client <name>` pins the client name the relay sends in its hello
//!   (the hyperjam setup passes `--client hyperjam`); without it the name comes from `initialize`.
//! * **Server** (inside the app, Settings › General › Let AI apps control wav0 Studio): a loopback TCP
//!   listener. A connection first sends `{"secret", "client"}`; the secret is the one in the
//!   discovery file ([discovery_path], 0600 on macOS and Linux), so only programs that can read
//!   this user's files get in. Each call is handed to the UI thread as [JobResult::Mcp] and
//!   answered from there ([Controller::mcp_handle]); the audio thread is never involved.
//!
//! Every edit goes through `assistant::plan` and `commit`: validated first, one undo step
//! ("AI App Edit"), nothing applied when any action is invalid.

use crate::controller::{Controller, JobResult};
use dstudio_core::assistant::{self, Mode};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

/// The undo label for every edit an AI app makes.
pub const UNDO_LABEL: &str = "AI App Edit";
/// MCP protocol revision the relay answers `initialize` with.
const PROTOCOL_VERSION: &str = "2025-06-18";
/// How long a call waits for the app. Long enough for the user to answer "Allow?".
const CALL_TIMEOUT: Duration = Duration::from_secs(120);
/// Maximum simultaneous local connections handled before authentication.
const MAX_CONNECTIONS: usize = 16;
/// Maximum size of the pre-authentication hello line.
const MAX_HELLO_BYTES: usize = 16 * 1024;
/// Maximum size of a subsequent authenticated call line.
const MAX_CALL_BYTES: usize = 1024 * 1024;
/// How long an unauthenticated socket has to finish sending its hello line.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const NOT_RUNNING: &str = "wav0 Studio isn't reachable. Open wav0 Studio and turn on Settings › General › Let AI apps control \
     wav0 Studio, then try again.";
/// The MCP client name of a hyperjam (spec 032): Settings › General › Connect hyperjam allows it
/// up front, and its setup snippet starts the relay with `--client hyperjam`.
pub const HYPERJAM: &str = "hyperjam";
/// The key AI apps file the relay under in their `mcpServers` config.
const SERVER_KEY: &str = "wav0-studio";

/// The discovery file: where the running app writes its port and secret.
/// `DSTUDIO_MCP_FILE` overrides it (tests).
pub fn discovery_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DSTUDIO_MCP_FILE") {
        return Some(PathBuf::from(p));
    }
    Some(crate::prefs::support_dir()?.join("mcp.json"))
}

/// `get_builtin_devices`: the whole catalogue with every parameter is far larger than an AI app
/// will take as one tool result, so by default it is a short list, and parameters come on request.
pub fn builtin_devices(args: &Value) -> Value {
    let all = assistant::builtin_catalog();
    let all = all.as_array().cloned().unwrap_or_default();
    if let Some(ids) = args.get("ids").and_then(Value::as_array) {
        let ids: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
        return all.into_iter().filter(|d| d["id"].as_str().is_some_and(|id| ids.contains(&id))).collect();
    }
    let q = args.get("query").and_then(Value::as_str).unwrap_or("").to_lowercase();
    all.iter()
        .filter(|d| {
            q.is_empty() || ["id", "name", "kind", "category"].iter().any(|k| d[*k].as_str().is_some_and(|v| v.to_lowercase().contains(&q)))
        })
        .map(|d| json!({"id": d["id"], "name": d["name"], "kind": d["kind"], "category": d["category"]}))
        .collect()
}

/// The tools an AI app sees (`tools/list`).
pub fn tools() -> Value {
    let actions = assistant::tool_schema()["properties"]["actions"].clone();
    let empty = json!({"type": "object", "properties": {}, "additionalProperties": false});
    json!([
        {
            "name": "get_project",
            "description": "The open wav0 Studio project: tempo, time signature, tracks with their clips, MIDI notes, \
                devices (effects and instrument, with changed parameters), sends and the project's audio files. \
                Positions are ticks (960 per quarter note). `next_id_hint` is the id the next new object gets. \
                Read this before apply_actions so you use real ids.",
            "inputSchema": empty,
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "get_builtin_devices",
            "description": "The built-in effects and instruments you can add with an `add_builtin_device` action. \
                Without `ids` it lists each device's id, name, kind and category (narrow it with `query`, e.g. \
                \"reverb\" or \"Dynamics\"). Pass `ids` to get those devices' parameters as \
                [id, min, max, default, unit] before setting them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Only devices whose id, name, kind or category contains this (any case)."},
                    "ids": {"type": "array", "items": {"type": "string"}, "description": "Device ids to return in full, with parameters."},
                },
                "additionalProperties": false,
            },
            "annotations": {"readOnlyHint": true},
        },
        {
            "name": "apply_actions",
            "description": "Change the project. All actions are checked together first and applied as ONE undo step \
                (\"AI App Edit\"); if any action is invalid nothing changes and the error says which one. \
                To refer to a track or clip you create in the same call, give it the id `next_id_hint` from \
                get_project (then +1 for each further new object) instead of 0. `highlight` points at a control \
                in wav0 Studio's window; `explain` is ignored here (say it to the user yourself).",
            "inputSchema": {"type": "object", "required": ["actions"], "properties": {"actions": actions}},
        },
        {"name": "undo", "description": "Undo the last change in wav0 Studio (any change, not only yours).", "inputSchema": empty},
        {"name": "redo", "description": "Redo the last undone change.", "inputSchema": empty},
        {
            "name": "transport",
            "description": "Start or stop playback.",
            "inputSchema": {"type": "object", "required": ["action"], "properties": {"action": {"enum": ["play", "stop"]}}},
        },
    ])
}

fn app_exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "device-studio".into())
}

/// The Claude Desktop (and Cursor, Claude Code...) config entry that starts the relay.
pub fn setup_snippet() -> String {
    serde_json::to_string_pretty(&json!({"mcpServers": {SERVER_KEY: {"command": app_exe(), "args": ["mcp"]}}})).unwrap_or_default()
}

/// Settings › General › Connect hyperjam (spec 032): the same relay, told to introduce itself as
/// `hyperjam`, which that button has already allowed.
pub fn hyperjam_snippet() -> String {
    serde_json::to_string_pretty(&json!({"mcpServers": {SERVER_KEY: {"command": app_exe(), "args": ["mcp", "--client", HYPERJAM]}}}))
        .unwrap_or_default()
}

/// A client name as the app shows and remembers it: no control characters, at most 60 characters.
fn clean_client(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(60).collect()
}

/// `--client <name>` among the relay's arguments (those after `mcp`), if given and not blank.
pub fn pinned_client(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == "--client")?;
    Some(clean_client(args.get(i + 1)?.trim())).filter(|c| !c.is_empty())
}

// ---------------------------------------------------------------- relay (device-studio mcp)

/// One MCP message in, at most one out. `call` forwards a `tools/call` to the app. A `pinned`
/// client name (`--client`) is kept even when `initialize` names another.
pub fn relay_message(
    msg: &Value,
    client: &mut String,
    pinned: bool,
    call: &mut dyn FnMut(&str, &str, &Value) -> Result<Value, String>,
) -> Option<Value> {
    let id = msg.get("id").cloned()?; // notifications get no answer
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => {
            if let Some(name) = msg.pointer("/params/clientInfo/name").and_then(Value::as_str)
                && !pinned
            {
                *client = clean_client(name);
            }
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": SERVER_KEY, "title": "wav0 Studio", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "wav0 Studio is a digital audio workstation. Call get_project first, then apply_actions to edit.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            match call(client, name, &args) {
                Ok(v) => json!({"content": [{"type": "text", "text": v.to_string()}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {method}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// A connection to the running app, opened on the first call and again after a failure.
struct AppLink(Option<(TcpStream, BufReader<TcpStream>)>);

impl AppLink {
    fn call(&mut self, client: &str, name: &str, args: &Value) -> Result<Value, String> {
        if self.0.is_none() {
            self.0 = Some(connect(client).map_err(|_| NOT_RUNNING.to_string())?);
        }
        let result = (|| {
            let (w, r) = self.0.as_mut().ok_or(NOT_RUNNING)?;
            writeln!(w, "{}", json!({"name": name, "arguments": args})).map_err(|_| NOT_RUNNING)?;
            let mut line = String::new();
            if r.read_line(&mut line).map_err(|_| NOT_RUNNING)? == 0 {
                return Err(NOT_RUNNING.to_string());
            }
            let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            match v.get("error").and_then(Value::as_str) {
                Some(e) => Err(e.to_string()),
                None => Ok(v.get("ok").cloned().unwrap_or(Value::Null)),
            }
        })();
        if result.as_ref().is_err_and(|e| e == NOT_RUNNING) {
            self.0 = None;
        }
        result
    }
}

fn connect(client: &str) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    let path = discovery_path().ok_or("no discovery file")?;
    let d: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let port = d.get("port").and_then(Value::as_u64).ok_or("no port")? as u16;
    let secret = d.get("secret").and_then(Value::as_str).ok_or("no secret")?;
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(CALL_TIMEOUT + Duration::from_secs(5))).ok();
    writeln!(s, "{}", json!({"secret": secret, "client": client})).map_err(|e| e.to_string())?;
    let r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
    Ok((s, r))
}

/// `device-studio mcp [--client <name>]`: relay MCP on stdin/stdout until stdin closes.
/// `args` are the arguments after `mcp`. Returns the exit code.
pub fn run_relay(args: &[String]) -> i32 {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    let pinned = pinned_client(args);
    let mut client = pinned.clone().unwrap_or_else(|| String::from("AI app"));
    let mut link = AppLink(None);
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => relay_message(&msg, &mut client, pinned.is_some(), &mut |c, n, a| link.call(c, n, a)),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(reply) = reply
            && (writeln!(out, "{reply}").is_err() || out.flush().is_err())
        {
            break;
        }
    }
    0
}

// ---------------------------------------------------------------- server (inside the app)

/// A call from an AI app, waiting on the UI thread.
pub struct McpCall {
    pub client: String,
    pub name: String,
    pub args: Value,
    pub reply: Sender<Result<Value, String>>,
}

impl std::fmt::Debug for McpCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "McpCall({}, {})", self.client, self.name)
    }
}

/// The running listener; dropping it stops listening and removes the discovery file.
pub struct McpServer {
    stop: Arc<AtomicBool>,
    file: Option<PathBuf>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub port: u16,
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// A 128-bit secret from the operating system's cryptographic random source.
fn new_secret() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("OS cryptographic RNG unavailable");
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[derive(Clone, Copy)]
struct ServerLimits {
    max_connections: usize,
    max_hello_bytes: usize,
    max_call_bytes: usize,
    hello_timeout: Duration,
}

impl Default for ServerLimits {
    fn default() -> Self {
        Self {
            max_connections: MAX_CONNECTIONS,
            max_hello_bytes: MAX_HELLO_BYTES,
            max_call_bytes: MAX_CALL_BYTES,
            hello_timeout: HELLO_TIMEOUT,
        }
    }
}

struct ConnectionGuard(Arc<AtomicUsize>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_connection(active: &AtomicUsize, limit: usize) -> bool {
    let mut cur = active.load(Ordering::Acquire);
    loop {
        if cur >= limit {
            return false;
        }
        match active.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return true,
            Err(next) => cur = next,
        }
    }
}

/// Compare without stopping at the first difference.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Start listening on loopback and write the discovery file (`file`, None = don't write one).
pub fn start(jobs: Sender<JobResult>, file: Option<PathBuf>) -> Result<McpServer, String> {
    start_with_limits(jobs, file, ServerLimits::default())
}

fn start_with_limits(jobs: Sender<JobResult>, file: Option<PathBuf>, limits: ServerLimits) -> Result<McpServer, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let secret = new_secret();
    if let Some(f) = &file {
        write_private(f, &json!({"port": port, "secret": secret, "pid": std::process::id()}).to_string())?;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let active = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("mcp-listen".into())
        .spawn(move || {
            while !stop2.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((s, _)) => {
                        if try_acquire_connection(&active, limits.max_connections) {
                            let active_conn = active.clone();
                            let (jobs, secret, stop) = (jobs.clone(), secret.clone(), stop2.clone());
                            let spawned = std::thread::Builder::new().name("mcp-conn".into()).spawn(move || {
                                let _guard = ConnectionGuard(active_conn);
                                serve(s, &jobs, &secret, &stop, limits);
                            });
                            if spawned.is_err() {
                                active.fetch_sub(1, Ordering::AcqRel);
                            }
                        } else {
                            let _ = s.shutdown(Shutdown::Both);
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(McpServer { stop, file, port })
}

fn write_private(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

enum LineRead {
    Ok(String),
    Eof,
    TimedOut,
    TooLong,
}

fn read_line_limited<R: BufRead>(r: &mut R, max_bytes: usize, stop: &AtomicBool, deadline: Option<Instant>) -> LineRead {
    let mut buf = Vec::new();
    loop {
        if stop.load(Ordering::Relaxed) || deadline.is_some_and(|d| Instant::now() >= d) {
            return LineRead::TimedOut;
        }
        let chunk = match r.fill_buf() {
            Ok([]) => return if buf.is_empty() { LineRead::Eof } else { LineRead::Ok(String::from_utf8_lossy(&buf).into_owned()) },
            Ok(c) => c,
            Err(e)
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) =>
            {
                continue;
            }
            Err(_) => return LineRead::Eof,
        };
        if let Some(nl) = chunk.iter().position(|&b| b == b'\n') {
            let take = nl + 1;
            if buf.len() + take > max_bytes {
                return LineRead::TooLong;
            }
            buf.extend_from_slice(&chunk[..take]);
            r.consume(take);
            return match String::from_utf8(buf) {
                Ok(s) => LineRead::Ok(s),
                Err(e) => LineRead::Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()),
            };
        }
        if buf.len() + chunk.len() > max_bytes {
            return LineRead::TooLong;
        }
        let n = chunk.len();
        buf.extend_from_slice(chunk);
        r.consume(n);
    }
}

/// One relay connection: the handshake, then calls until it closes or the server stops.
fn serve(s: TcpStream, jobs: &Sender<JobResult>, secret: &str, stop: &AtomicBool, limits: ServerLimits) {
    let _ = s.set_nonblocking(false);
    let poll = limits.hello_timeout.min(Duration::from_millis(100)).max(Duration::from_millis(10));
    let _ = s.set_read_timeout(Some(poll));
    let Ok(mut w) = s.try_clone() else { return };
    let mut r = BufReader::new(s);
    let hello_line = match read_line_limited(&mut r, limits.max_hello_bytes, stop, Some(Instant::now() + limits.hello_timeout)) {
        LineRead::Ok(l) => l,
        LineRead::TooLong => {
            let _ = writeln!(w, "{}", json!({"error": "wav0 Studio refused the connection."}));
            let _ = w.shutdown(Shutdown::Both);
            return;
        }
        LineRead::Eof | LineRead::TimedOut => {
            let _ = w.shutdown(Shutdown::Both);
            return;
        }
    };
    let hello: Value = serde_json::from_str(&hello_line).unwrap_or(Value::Null);
    if !hello.get("secret").and_then(Value::as_str).is_some_and(|got| same_secret(got, secret)) {
        let _ = writeln!(w, "{}", json!({"error": "wav0 Studio refused the connection."}));
        let _ = w.shutdown(Shutdown::Both);
        return;
    }
    let client = hello.get("client").and_then(Value::as_str).unwrap_or("AI app").to_string();
    loop {
        let line = match read_line_limited(&mut r, limits.max_call_bytes, stop, None) {
            LineRead::Ok(l) => l,
            LineRead::TooLong => {
                let _ = writeln!(w, "{}", json!({"error": "Request exceeded maximum size."}));
                let _ = w.shutdown(Shutdown::Both);
                return;
            }
            LineRead::Eof | LineRead::TimedOut => return,
        };
        let msg: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let (tx, rx) = mpsc::channel();
        let call = McpCall {
            client: client.clone(),
            name: msg.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
            args: msg.get("arguments").cloned().unwrap_or(json!({})),
            reply: tx,
        };
        let answer = if jobs.send(JobResult::Mcp(call)).is_err() {
            Err(NOT_RUNNING.to_string())
        } else {
            rx.recv_timeout(CALL_TIMEOUT)
                .unwrap_or_else(|_| Err("wav0 Studio didn't answer in time. Is a dialog open in wav0 Studio?".into()))
        };
        let out = match answer {
            Ok(v) => json!({"ok": v}),
            Err(e) => json!({"error": e}),
        };
        if writeln!(w, "{out}").is_err() {
            return;
        }
    }
}

// ---------------------------------------------------------------- the UI thread's side

/// What the app knows about AI apps this run.
#[derive(Default)]
pub struct McpState {
    pub server: Option<McpServer>,
    /// The app waiting on "Allow …?" and its calls, answered when the user decides.
    pub asking: Option<(String, Vec<McpCall>)>,
    /// Apps the user refused this run.
    pub denied: Vec<String>,
    /// The last app that made a call (Settings shows it).
    pub last_client: Option<String>,
    /// Settings › General › Copy setup was pressed (the "Copied" note).
    pub copied: bool,
    /// Settings › General › Connect hyperjam was pressed (its "Copied" note).
    pub hyperjam_copied: bool,
}

impl Controller {
    /// Start or stop the server to match the preference.
    pub fn mcp_sync(&mut self) {
        let want = self.settings.prefs.ai_apps;
        if want && self.mcp.server.is_none() {
            match start(self.jobs_tx.clone(), discovery_path()) {
                Ok(s) => self.mcp.server = Some(s),
                Err(e) => self.set_status(format!("Couldn't let AI apps connect: {e}"), 6),
            }
        } else if !want && self.mcp.server.is_some() {
            self.mcp.server = None;
            if let Some((_, calls)) = self.mcp.asking.take() {
                for c in calls {
                    let _ = c.reply.send(Err(NOT_RUNNING.into()));
                }
            }
        }
    }

    /// Settings › General › Copy setup was pressed (the config is copied by the UI).
    pub fn mcp_copied(&mut self) {
        self.mcp.copied = true;
        self.set_status("Copied. Paste it into your AI app's MCP settings (Claude Desktop: Settings › Developer › Edit Config)", 6);
        self.ui_dirty = true;
    }

    /// Settings › General › Connect hyperjam (spec 032): turn the server on, allow `hyperjam`
    /// so it is never asked "Allow?", and note that its setup was copied (the UI copies it).
    /// Loopback only and the same per-install secret as every other AI app.
    pub fn mcp_connect_hyperjam(&mut self) {
        self.settings.prefs.ai_apps = true;
        if !self.settings.prefs.ai_apps_allowed.iter().any(|c| c == HYPERJAM) {
            self.settings.prefs.ai_apps_allowed.push(HYPERJAM.into());
        }
        self.mcp.denied.retain(|c| c != HYPERJAM);
        self.save_prefs();
        self.mcp_sync();
        self.mcp.hyperjam_copied = true;
        if self.mcp.server.is_some() {
            self.set_status("Copied the hyperjam setup. Paste it into your hyperjam's MCP servers.", 6);
        }
        self.ui_dirty = true;
    }

    /// The line under the switch.
    pub fn mcp_status_text(&self) -> String {
        match (&self.mcp.server, &self.mcp.last_client) {
            (Some(_), Some(app)) if app == HYPERJAM => "On. hyperjam connected.".into(),
            (None, _) if self.settings.prefs.ai_apps => "Couldn't start; turn it off and on again.".into(),
            (None, _) => "AI apps such as Claude Desktop can read and edit your project once this is on.".into(),
            (Some(_), Some(app)) => format!("On. Last used by {app}."),
            (Some(_), None) => "On. Waiting for an AI app; Copy setup gives it what it needs.".into(),
        }
    }

    /// Settings › General › Let AI apps control wav0 Studio.
    /// Turning AI control off clears remembered client approvals so any future
    /// session re-prompts before applying edits.
    pub fn mcp_toggle(&mut self) {
        self.settings.prefs.ai_apps = !self.settings.prefs.ai_apps;
        if !self.settings.prefs.ai_apps {
            self.settings.prefs.ai_apps_allowed.clear();
            self.mcp.denied.clear();
            self.mcp.last_client = None;
        }
        self.save_prefs();
        self.mcp_sync();
        self.ui_dirty = true;
    }

    /// A call from an AI app (poll_jobs).
    pub fn mcp_call(&mut self, call: McpCall) {
        self.mcp.last_client = Some(call.client.clone());
        self.ui_dirty = true;
        if self.mcp.server.is_none() {
            let _ = call.reply.send(Err(NOT_RUNNING.into()));
        } else if self.mcp.denied.contains(&call.client) {
            let _ = call.reply.send(Err(format!("You chose not to let {} change projects in wav0 Studio this session.", call.client)));
        } else if self.settings.prefs.ai_apps_allowed.contains(&call.client) {
            let r = self.mcp_handle(&call.name, &call.args);
            let _ = call.reply.send(r);
        } else {
            match &mut self.mcp.asking {
                Some((client, calls)) if *client == call.client => calls.push(call),
                Some(_) => {
                    let _ = call.reply.send(Err("wav0 Studio is asking about another app; try again in a moment.".into()));
                }
                None => self.mcp.asking = Some((call.client.clone(), vec![call])),
            }
        }
    }

    /// "Allow <app> to change your projects?" answered.
    pub fn mcp_answer(&mut self, allow: bool) {
        let Some((client, calls)) = self.mcp.asking.take() else { return };
        if allow {
            self.settings.prefs.ai_apps_allowed.push(client);
            self.save_prefs();
            for c in calls {
                let r = self.mcp_handle(&c.name, &c.args);
                let _ = c.reply.send(r);
            }
        } else {
            for c in &calls {
                let _ = c.reply.send(Err(format!("You chose not to let {client} change projects in wav0 Studio.")));
            }
            self.mcp.denied.push(client);
        }
        self.ui_dirty = true;
    }

    /// Run one tool on the open project.
    pub fn mcp_handle(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "get_project" => {
                let mut state = assistant::describe_state(self.project());
                state["next_id_hint"] = json!(self.project().next_id);
                Ok(state)
            }
            "get_builtin_devices" => Ok(builtin_devices(args)),
            "apply_actions" => {
                if self.midi_in.pass.is_some() || self.rec.recording {
                    return Err("wav0 Studio is recording; try again when it stops.".into());
                }
                let actions = args.get("actions").cloned().unwrap_or(json!([]));
                let turn = assistant::parse_turn(&json!({"actions": actions}).to_string()).map_err(|e| match e {
                    assistant::AssistantError::Malformed(m) => {
                        format!("Nothing was changed: those actions don't match the apply_actions schema ({m})")
                    }
                    e => format!("Nothing was changed: {e}"),
                })?;
                let mut plan = assistant::plan(&self.doc, Mode::Assist, &turn).map_err(|e| format!("Nothing was changed: {e}"))?;
                if let Some(dstudio_core::Command::Batch { label, .. }) = &mut plan.batch {
                    *label = UNDO_LABEL.into();
                }
                if plan.batch.is_some() {
                    assistant::commit(&mut self.doc, &plan).map_err(|e| format!("Nothing was changed: {e}"))?;
                    self.after_change();
                }
                let until = std::time::Instant::now() + Duration::from_secs(6);
                self.assistant.highlights = plan
                    .highlights
                    .iter()
                    .map(|(t, n)| crate::assistant_panel::Highlight { target: t.clone(), note: n.clone(), until })
                    .collect();
                if !plan.summary.is_empty() {
                    self.set_status(plan.summary.join(" "), 4);
                }
                Ok(json!({"applied": plan.summary, "highlighted": plan.highlights.len(), "next_id_hint": self.project().next_id}))
            }
            "undo" | "redo" => {
                let undo = name == "undo";
                let step = if undo { self.doc.undo_label() } else { self.doc.redo_label() }.map(str::to_string);
                let Some(step) = step else {
                    return Err(format!("There is nothing to {name}."));
                };
                let applied = if undo { self.try_undo()? } else { self.try_redo()? };
                if !applied {
                    return Err(format!("There is nothing to {name}."));
                }
                Ok(
                    json!({if undo { "undid" } else { "redid" }: step, "next_undo": self.doc.undo_label(), "next_redo": self.doc.redo_label()}),
                )
            }
            "transport" => {
                let play = args.get("action").and_then(Value::as_str) == Some("play");
                if play != self.engine.transport().playing {
                    if play { self.play_toggle() } else { self.stop_return() }
                }
                Ok(json!({"playing": self.engine.transport().playing}))
            }
            other => Err(format!("wav0 Studio has no tool {other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(id: u64, method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    }

    #[test]
    fn the_relay_answers_the_handshake_and_lists_tools_without_the_app() {
        let mut client = String::new();
        let mut never = |_: &str, _: &str, _: &Value| -> Result<Value, String> { panic!("no call expected") };
        let init = relay_message(&rpc(1, "initialize", json!({"clientInfo": {"name": "Claude Desktop"}})), &mut client, false, &mut never)
            .unwrap();
        assert_eq!(init["result"]["capabilities"]["tools"], json!({}));
        assert_eq!(client, "Claude Desktop");
        assert!(relay_message(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), &mut client, false, &mut never).is_none());
        let list = relay_message(&rpc(2, "tools/list", json!({})), &mut client, false, &mut never).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["get_project", "get_builtin_devices", "apply_actions", "undo", "redo", "transport"]);
        let bad = relay_message(&rpc(3, "resources/list", json!({})), &mut client, false, &mut never).unwrap();
        assert_eq!(bad["error"]["code"], -32601);
    }

    #[test]
    fn builtin_devices_are_a_short_list_until_asked_for_parameters() {
        let list = builtin_devices(&json!({}));
        let list = list.as_array().unwrap();
        assert!(list.len() > 10 && list.iter().all(|d| d.get("params").is_none()));
        assert!(list.to_vec().iter().map(|d| d.to_string().len()).sum::<usize>() < 8_000, "the list stays small");
        let reverb = builtin_devices(&json!({"query": "REVERB"}));
        assert!(!reverb.as_array().unwrap().is_empty());
        assert!(reverb.as_array().unwrap().iter().all(|d| d.to_string().to_lowercase().contains("reverb")));
        let full = builtin_devices(&json!({"ids": ["compressor"]}));
        assert_eq!(full.as_array().unwrap().len(), 1);
        assert!(full[0]["params"].as_array().is_some_and(|p| !p.is_empty()));
    }

    #[test]
    fn a_tool_error_is_a_result_the_ai_app_can_read() {
        let mut client = "x".to_string();
        let mut down = |_: &str, _: &str, _: &Value| -> Result<Value, String> { Err(NOT_RUNNING.into()) };
        let r =
            relay_message(&rpc(4, "tools/call", json!({"name": "get_project", "arguments": {}})), &mut client, false, &mut down).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("Let AI apps control wav0 Studio"));
    }

    #[test]
    fn the_server_refuses_a_wrong_secret_and_forwards_calls_after_the_right_one() {
        let file = std::env::temp_dir().join(format!("dstudio-mcp-test-{}.json", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let server = start(tx, Some(file.clone())).unwrap();
        let d: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }

        let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        writeln!(s, "{}", json!({"secret": "0".repeat(32), "client": "x"})).unwrap();
        let mut line = String::new();
        BufReader::new(&s).read_line(&mut line).unwrap();
        assert!(line.contains("refused"), "{line}");

        // Answer calls on a stand-in UI thread.
        std::thread::spawn(move || {
            while let Ok(JobResult::Mcp(c)) = rx.recv() {
                let _ = c.reply.send(Ok(json!({"tool": c.name, "client": c.client})));
            }
        });
        let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        writeln!(s, "{}", json!({"secret": d["secret"], "client": "Test App"})).unwrap();
        writeln!(s, "{}", json!({"name": "get_project", "arguments": {}})).unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        line.clear();
        r.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["ok"], json!({"tool": "get_project", "client": "Test App"}));

        drop(server);
        assert!(!file.exists(), "turning it off removes the discovery file");
    }

    #[test]
    fn the_setup_snippet_starts_the_relay() {
        let v: Value = serde_json::from_str(&setup_snippet()).unwrap();
        assert_eq!(v["mcpServers"]["wav0-studio"]["args"], json!(["mcp"]));
    }

    #[test]
    fn the_hyperjam_snippet_starts_the_relay_as_hyperjam() {
        let v: Value = serde_json::from_str(&hyperjam_snippet()).unwrap();
        let entry = &v["mcpServers"]["wav0-studio"];
        assert_eq!(entry["command"], serde_json::from_str::<Value>(&setup_snippet()).unwrap()["mcpServers"]["wav0-studio"]["command"]);
        let args: Vec<String> = entry["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
        assert_eq!(args, ["mcp", "--client", "hyperjam"]);
        assert_eq!(pinned_client(&args[1..]).as_deref(), Some(HYPERJAM), "the relay reads back the name the snippet gives it");
    }

    #[test]
    fn a_pinned_client_name_survives_initialize() {
        assert_eq!(pinned_client(&[]), None);
        assert_eq!(pinned_client(&["--client".into()]), None);
        assert_eq!(pinned_client(&["--client".into(), "  ".into()]), None);
        assert_eq!(pinned_client(&["--client".into(), "hyper\u{7}jam".into()]).as_deref(), Some("hyperjam"));
        let mut never = |_: &str, _: &str, _: &Value| -> Result<Value, String> { panic!("no call expected") };
        let init = rpc(1, "initialize", json!({"clientInfo": {"name": "some-mcp-client"}}));
        let mut client = HYPERJAM.to_string();
        relay_message(&init, &mut client, true, &mut never).unwrap();
        assert_eq!(client, HYPERJAM);
        relay_message(&init, &mut client, false, &mut never).unwrap();
        assert_eq!(client, "some-mcp-client");
        // The pinned name is what reaches the app with each call (and so in the hello).
        let mut seen = String::new();
        let mut record = |c: &str, _: &str, _: &Value| -> Result<Value, String> {
            seen = c.to_string();
            Ok(json!({}))
        };
        let mut client = HYPERJAM.to_string();
        relay_message(&init, &mut client, true, &mut record).unwrap();
        relay_message(&rpc(2, "tools/call", json!({"name": "get_project", "arguments": {}})), &mut client, true, &mut record).unwrap();
        assert_eq!(seen, HYPERJAM);
    }

    #[test]
    fn connect_hyperjam_turns_the_server_on_and_allows_hyperjam_without_asking() {
        let file = std::env::temp_dir().join(format!("dstudio-mcp-hyperjam-{}.json", std::process::id()));
        // The discovery file goes to a temp path, not the real support folder. (A test Controller
        // has no preferences path, so nothing is saved.)
        // SAFETY: no other test reads or writes DSTUDIO_MCP_FILE.
        unsafe { std::env::set_var("DSTUDIO_MCP_FILE", &file) };
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.settings.prefs.ai_apps = false;
        c.mcp.denied.push(HYPERJAM.into());
        c.mcp_connect_hyperjam();
        c.mcp_connect_hyperjam(); // pressing it twice allows hyperjam once
        assert!(c.settings.prefs.ai_apps);
        assert!(c.mcp.server.is_some(), "the loopback server is running");
        assert_eq!(c.settings.prefs.ai_apps_allowed, [HYPERJAM]);
        assert!(c.mcp.hyperjam_copied);
        assert_eq!(c.mcp_status_text(), "On. Waiting for an AI app; Copy setup gives it what it needs.");
        let (tx, rx) = mpsc::channel();
        c.mcp_call(McpCall { client: HYPERJAM.into(), name: "get_project".into(), args: json!({}), reply: tx });
        assert!(c.mcp.asking.is_none(), "hyperjam is not asked Allow?");
        assert!(rx.recv().unwrap().is_ok());
        assert_eq!(c.mcp_status_text(), "On. hyperjam connected.");
        c.mcp.server = None;
        assert!(!file.exists(), "stopping the server removes the discovery file");
    }

    #[test]
    fn new_secret_returns_unique_32_hex_chars() {
        let a = new_secret();
        let b = new_secret();
        assert_eq!(a.len(), 32);
        assert_eq!(b.len(), 32);
        assert!(a.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')));
        assert!(b.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')));
        assert_ne!(a, b);
    }

    #[test]
    fn server_enforces_hello_timeout_line_limit_and_connection_cap() {
        let file = std::env::temp_dir().join(format!("dstudio-mcp-bounds-{}.json", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let limits =
            ServerLimits { max_connections: 2, max_hello_bytes: 256, max_call_bytes: 512, hello_timeout: Duration::from_millis(200) };
        let server = start_with_limits(tx, Some(file.clone()), limits).unwrap();
        let d: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let secret = d["secret"].as_str().unwrap().to_string();

        // 1. Silent connection is closed after hello_timeout.
        let silent = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        silent.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = String::new();
        let n = BufReader::new(&silent).read_line(&mut buf).unwrap();
        assert_eq!(n, 0, "silent connection must be closed on timeout");

        // 2. Oversized hello line gets refused and closed without allocating past max_hello_bytes.
        let mut big = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        big.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let oversized = format!("{{\"secret\":\"{}\"}}\n", "x".repeat(300));
        let _ = big.write_all(oversized.as_bytes());
        buf.clear();
        let _ = BufReader::new(&big).read_line(&mut buf);
        assert!(buf.contains("refused") || buf.is_empty(), "{buf}");

        // 3. Connections beyond max_connections (2) are dropped while held slots stay occupied.
        std::thread::spawn(move || {
            while let Ok(JobResult::Mcp(c)) = rx.recv() {
                let _ = c.reply.send(Ok(json!({"pong": c.client})));
            }
        });
        let open_authed = |name: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            writeln!(s, "{}", json!({"secret": secret, "client": name})).unwrap();
            writeln!(s, "{}", json!({"name": "get_project", "arguments": {}})).unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.contains("pong"), "{line}");
            s
        };
        let _c1 = open_authed("C1");
        let _c2 = open_authed("C2");
        let c3 = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        c3.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        buf.clear();
        let n = BufReader::new(&c3).read_line(&mut buf).unwrap_or(0);
        assert_eq!(n, 0, "connection past max_connections must be rejected immediately");

        drop(server);
    }

    #[test]
    fn toggling_ai_apps_off_revokes_allowed_clients() {
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.settings.prefs.ai_apps = true;
        c.settings.prefs.ai_apps_allowed = vec!["Claude Desktop".into()];
        c.mcp.denied.push("Denied".into());
        c.mcp.last_client = Some("Claude Desktop".into());

        // Turn AI control off -> clears allowed & session state.
        c.mcp_toggle();
        assert!(!c.settings.prefs.ai_apps);
        assert!(c.settings.prefs.ai_apps_allowed.is_empty());
        assert!(c.mcp.denied.is_empty());
        assert!(c.mcp.last_client.is_none());

        // Turn back on with an in-memory server: previously allowed client must prompt again.
        c.settings.prefs.ai_apps = true;
        c.mcp.server = Some(start(c.jobs_tx.clone(), None).unwrap());
        let (tx, rx) = mpsc::channel();
        c.mcp_call(McpCall { client: "Claude Desktop".into(), name: "get_project".into(), args: json!({}), reply: tx });
        assert_eq!(c.mcp.asking.as_ref().map(|(name, _)| name.as_str()), Some("Claude Desktop"));
        c.mcp_answer(false);
        assert!(rx.recv().unwrap().is_err());
    }

    #[test]
    fn mcp_undo_and_redo_report_errors_when_blocked_or_failing() {
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let track = c.project().tracks[0].id;
        c.execute(dstudio_core::Command::SetTrackMute { track, mute: true });
        assert!(c.project().track(track).unwrap().mute);

        // Active MIDI pass locks history: MCP must return Err instead of claiming success.
        c.midi_in.pass = Some(crate::midi_in::MidiPass::default());
        assert!(c.mcp_handle("undo", &json!({})).is_err());
        assert!(c.project().track(track).unwrap().mute);

        // Once unlocked, undo succeeds and reports the undone step; redo fails when locked.
        c.midi_in.pass = None;
        let ok = c.mcp_handle("undo", &json!({})).unwrap();
        assert_eq!(ok["undid"], "Mute Change");
        assert!(!c.project().track(track).unwrap().mute);

        c.midi_in.pass = Some(crate::midi_in::MidiPass::default());
        assert!(c.mcp_handle("redo", &json!({})).is_err());
        assert!(!c.project().track(track).unwrap().mute);
        c.midi_in.pass = None;

        // A failing Document::undo also surfaces Err through MCP rather than claiming success.
        let mut bad_proj = dstudio_core::Project::default();
        bad_proj.tracks[0].gain = -1.0;
        let bad_track = bad_proj.tracks[0].id;
        let engine2 = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c2 = Controller::new(engine2, bad_proj);
        c2.execute(dstudio_core::Command::SetTrackGain { track: bad_track, gain: 1.0 });
        assert!(c2.mcp_handle("undo", &json!({})).is_err());
    }
}
