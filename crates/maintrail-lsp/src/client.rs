//! A minimal JSON-RPC client over a language server's stdio: requests with
//! timeouts, many in flight at once, and the server's indexing progress.

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::oneshot;

use crate::ServerLaunch;

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RpcError {
    Timeout,
    /// The server exited or closed its output; the text says how.
    Dead(String),
    /// The server answered with an error.
    Server(String),
}

type Pending = HashMap<i64, oneshot::Sender<Result<Value, RpcError>>>;

/// What the server has said about its own state.
#[derive(Debug)]
pub(crate) struct Activity {
    /// Work-done progress tokens begun and not yet ended.
    active: HashSet<String>,
    seen_progress: bool,
    /// rust-analyzer's `experimental/serverStatus` quiescence, once sent.
    quiescent: Option<bool>,
    /// The last progress begin or end, or the server start.
    last_change: Instant,
    started: Instant,
    /// Latest percentage reported by any progress.
    pub percentage: Option<u32>,
    /// How the server died, once it has.
    pub dead: Option<String>,
}

impl Activity {
    /// Done loading: the server says so, or no progress is running and none
    /// started for `quiet` (after a `grace` for the first one to begin).
    pub fn is_ready(&self, quiet: Duration, grace: Duration) -> bool {
        if let Some(quiescent) = self.quiescent {
            return quiescent;
        }
        self.active.is_empty()
            && self.last_change.elapsed() >= quiet
            && (self.seen_progress || self.started.elapsed() >= grace)
    }

    /// Waits for loading anew: something was asked of the server (opening
    /// documents) that may start more work, so a fresh grace period begins.
    pub fn expect_more(&mut self) {
        let now = Instant::now();
        self.seen_progress = false;
        self.started = now;
        self.last_change = now;
    }
}

/// A running language server.
pub(crate) struct Client {
    stdin: Arc<tokio::sync::Mutex<ChildStdin>>,
    pending: Arc<Mutex<Pending>>,
    next_id: AtomicI64,
    activity: Arc<Mutex<Activity>>,
    child: Mutex<Child>,
}

/// How many lines of the server's stderr are kept to explain a crash.
const STDERR_LINES: usize = 5;

impl Client {
    /// Starts the server in `cwd`. Answers the server's own requests with
    /// `null` (accepting progress tokens and capability registrations).
    pub fn spawn(launch: &ServerLaunch, cwd: &Path) -> std::io::Result<Client> {
        let mut command = Command::new(&launch.program);
        command
            .args(&launch.args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        crate::no_console_window(command.as_std_mut());
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");

        let now = Instant::now();
        let activity = Arc::new(Mutex::new(Activity {
            active: HashSet::new(),
            seen_progress: false,
            quiescent: None,
            last_change: now,
            started: now,
            percentage: None,
            dead: None,
        }));
        let pending: Arc<Mutex<Pending>> = Arc::default();
        let (replies_tx, mut replies_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();

        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let tail = Arc::clone(&stderr_tail);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut tail = lock(&tail);
                if tail.len() == STDERR_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
        });

        let (reader_pending, reader_activity) = (Arc::clone(&pending), Arc::clone(&activity));
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            while let Some(msg) = read_message(&mut reader).await {
                handle_message(msg, &reader_pending, &reader_activity, &replies_tx);
            }
            // Give stderr a moment to say why.
            tokio::time::sleep(Duration::from_millis(50)).await;
            let tail: Vec<String> = lock(&stderr_tail).iter().cloned().collect();
            let reason = if tail.is_empty() {
                "the server exited".to_string()
            } else {
                format!("the server exited: {}", tail.join(" / "))
            };
            lock(&reader_activity).dead = Some(reason.clone());
            for (_, waiter) in lock(&reader_pending).drain() {
                let _ = waiter.send(Err(RpcError::Dead(reason.clone())));
            }
        });

        let stdin = Arc::new(tokio::sync::Mutex::new(stdin));
        // Replies to the server's requests go out through the same pipe.
        let writer = Arc::clone(&stdin);
        tokio::spawn(async move {
            while let Some(reply) = replies_rx.recv().await {
                if write_message(&writer, &reply).await.is_err() {
                    break;
                }
            }
        });
        Ok(Client {
            stdin,
            pending,
            next_id: AtomicI64::new(1),
            activity,
            child: Mutex::new(child),
        })
    }

    async fn write(&self, msg: &Value) -> std::io::Result<()> {
        write_message(&self.stdin, msg).await
    }

    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        if let Some(reason) = self.dead() {
            return Err(RpcError::Dead(reason));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(e) = self.write(&msg).await {
            lock(&self.pending).remove(&id);
            return Err(RpcError::Dead(self.dead().unwrap_or_else(|| e.to_string())));
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(RpcError::Dead(self.dead().unwrap_or_default())),
            Err(_) => {
                lock(&self.pending).remove(&id);
                let _ = self.notify("$/cancelRequest", json!({ "id": id })).await;
                Err(RpcError::Timeout)
            }
        }
    }

    pub async fn notify(&self, method: &str, params: Value) -> std::io::Result<()> {
        self.write(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
            .await
    }

    pub fn activity(&self) -> std::sync::MutexGuard<'_, Activity> {
        lock(&self.activity)
    }

    pub fn dead(&self) -> Option<String> {
        self.activity().dead.clone()
    }

    /// Asks the server to exit, then makes sure it has.
    pub async fn shutdown(&self) {
        if self.dead().is_none() {
            let _ = self
                .request("shutdown", Value::Null, Duration::from_secs(2))
                .await;
            let _ = self.notify("exit", Value::Null).await;
        }
        self.kill();
    }

    /// Ends the server process and its children, without waiting: an npm
    /// server runs `node` under a `cmd.exe` wrapper on Windows, and killing
    /// only the wrapper would leave `node` running.
    pub fn kill(&self) {
        let mut child = lock(&self.child);
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        #[cfg(windows)]
        if let Some(pid) = child.id() {
            let mut taskkill = std::process::Command::new("taskkill");
            taskkill
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            crate::no_console_window(&mut taskkill);
            let _ = taskkill.status();
        }
        let _ = child.start_kill();
    }
}

fn handle_message(
    msg: Value,
    pending: &Mutex<Pending>,
    activity: &Mutex<Activity>,
    replies: &tokio::sync::mpsc::UnboundedSender<Value>,
) {
    let method = msg.get("method").and_then(Value::as_str);
    let id = msg.get("id");
    match (method, id) {
        // A response to one of ours.
        (None, Some(id)) => {
            let Some(waiter) = id.as_i64().and_then(|id| lock(pending).remove(&id)) else {
                return;
            };
            let result = match msg.get("error") {
                Some(err) => Err(RpcError::Server(
                    err["message"].as_str().unwrap_or("error").to_string(),
                )),
                None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = waiter.send(result);
        }
        // A request from the server: accept it.
        (Some(_), Some(id)) => {
            let _ = replies.send(json!({ "jsonrpc": "2.0", "id": id, "result": null }));
        }
        (Some("$/progress"), None) => {
            let token = match &msg["params"]["token"] {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let value = &msg["params"]["value"];
            let mut a = lock(activity);
            if let Some(p) = value["percentage"].as_u64() {
                a.percentage = Some(p.min(100) as u32);
            }
            match value["kind"].as_str() {
                Some("begin") => {
                    a.seen_progress = true;
                    a.active.insert(token);
                    a.last_change = Instant::now();
                }
                Some("end") => {
                    a.active.remove(&token);
                    a.last_change = Instant::now();
                }
                _ => {}
            }
        }
        (Some("experimental/serverStatus"), None) => {
            if let Some(q) = msg["params"]["quiescent"].as_bool() {
                let mut a = lock(activity);
                a.quiescent = Some(q);
                a.last_change = Instant::now();
            }
        }
        _ => {}
    }
}

async fn write_message(stdin: &tokio::sync::Mutex<ChildStdin>, msg: &Value) -> std::io::Result<()> {
    let body = msg.to_string();
    let mut stdin = stdin.lock().await;
    stdin
        .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .await?;
    stdin.write_all(body.as_bytes()).await?;
    stdin.flush().await
}

async fn read_message(reader: &mut (impl AsyncBufReadExt + Unpin)) -> Option<Value> {
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).await.ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse::<usize>().ok();
            }
        }
        let Some(length) = length else { continue };
        let mut body = vec![0; length];
        reader.read_exact(&mut body).await.ok()?;
        if let Ok(msg) = serde_json::from_slice(&body) {
            return Some(msg);
        }
    }
}

/// A panic while holding a lock leaves the data intact: keep going.
pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
