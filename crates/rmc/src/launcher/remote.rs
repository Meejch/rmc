//! Remote control of the running launcher over its instance socket (`rmc connect`,
//! `rmc disconnect`, `rmc status`), for automation such as Home Assistant via SSH.
//!
//! Protocol: one request line, one reply line. Requests are tab separated:
//! `show`, `connect\t<favorite>\t<wait>` (wait: `0`, seconds, or `default`),
//! `disconnect\t<favorite>`, `disconnect-all`,
//! `status`. Replies start with `ok` or `err`, a tab and a German message (`status`: JSON).
//! The socket is abstract (any local user could connect), so the launcher only answers
//! processes of its own user (SO_PEERCRED).

use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// Waiting time when neither `--wait=<s>` nor the favorite gives one: ten minutes.
pub const DEFAULT_WAIT_SECS: u64 = 600;

/// Waiting for the favorite to answer RDP before connecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Connect right away.
    No,
    /// The favorite's waiting time (`connect_wait`), else [`DEFAULT_WAIT_SECS`].
    Default,
    Secs(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Empty request (a client only checking that the launcher runs): no action.
    Ping,
    Show,
    /// Connect a favorite, optionally once it answers RDP.
    Connect {
        name: String,
        wait: Wait,
    },
    Disconnect {
        name: String,
    },
    DisconnectAll,
    Status,
}

impl Request {
    pub fn parse(line: &str) -> Result<Self, String> {
        let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
        let cmd = parts.next().unwrap_or_default();
        let name = parts.next().map(str::to_string);
        let needs_name = |n: Option<String>| n.filter(|n| !n.is_empty()).ok_or("Favorit fehlt");
        Ok(match cmd {
            "" | "ping" => Self::Ping,
            "show" => Self::Show,
            "connect" => {
                let name = needs_name(name)?;
                let wait = match parts.next() {
                    None | Some("") | Some("0") => Wait::No,
                    Some("default") => Wait::Default,
                    Some(w) => Wait::Secs(w.parse().map_err(|_| "ungültige Wartezeit")?),
                };
                Self::Connect { name, wait }
            }
            "disconnect" => Self::Disconnect {
                name: needs_name(name)?,
            },
            "disconnect-all" => Self::DisconnectAll,
            "status" => Self::Status,
            other => return Err(format!("unbekannter Befehl „{other}“")),
        })
    }

    pub fn to_line(&self) -> String {
        match self {
            Self::Ping => "ping".into(),
            Self::Show => "show".into(),
            Self::Connect { name, wait } => {
                let w = match wait {
                    Wait::No => "0".to_string(),
                    Wait::Default => "default".to_string(),
                    Wait::Secs(n) => n.to_string(),
                };
                format!("connect\t{name}\t{w}")
            }
            Self::Disconnect { name } => format!("disconnect\t{name}"),
            Self::DisconnectAll => "disconnect-all".into(),
            Self::Status => "status".into(),
        }
    }
}

/// Address of this user's launcher socket (RDPC_INSTANCE: own instance for tests).
pub fn instance_addr() -> std::io::Result<SocketAddr> {
    let base = std::env::var("RDPC_INSTANCE").unwrap_or_else(|_| super::INSTANCE_SOCKET.into());
    let name = format!("{base}-{}", unsafe { libc::getuid() });
    SocketAddr::from_abstract_name(name.as_bytes())
}

/// User id of the process on the other end of the socket.
pub fn peer_uid(s: &UnixStream) -> Option<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: valid socket, buffer and length of a ucred.
    let r = unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    (r == 0).then_some(cred.uid)
}

/// Serves one connection: checks the caller, reads the request, `answer` produces the reply.
pub fn serve(stream: UnixStream, answer: impl FnOnce(Request) -> String) {
    let own = unsafe { libc::getuid() };
    let mut out = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    if peer_uid(&stream) != Some(own) {
        let _ = out.write_all(b"err\tnur fuer den eigenen Benutzer\n");
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    // A second start sends "show"; a client only checking for the launcher sends nothing.
    let _ = BufReader::new(&stream).read_line(&mut line);
    let reply = match Request::parse(&line) {
        Ok(req) => answer(req),
        Err(e) => format!("err\t{e}"),
    };
    let _ = out.write_all(format!("{}\n", reply.replace('\n', " ")).as_bytes());
}

fn send_line(req: &Request) -> std::io::Result<String> {
    let mut s = UnixStream::connect_addr(&instance_addr()?)?;
    s.set_read_timeout(Some(Duration::from_secs(15)))?;
    s.write_all(format!("{}\n", req.to_line()).as_bytes())?;
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line)?;
    Ok(line.trim_end().to_string())
}

/// Whether a launcher of this user is running.
pub fn launcher_running() -> bool {
    instance_addr()
        .and_then(|a| UnixStream::connect_addr(&a))
        .is_ok()
}

/// Sends a request to the running launcher (`None`: no launcher running).
pub fn request(req: &Request) -> Result<Option<String>> {
    if !launcher_running() {
        return Ok(None);
    }
    let reply = send_line(req).context("Launcher antwortet nicht")?;
    if reply.is_empty() {
        bail!(
            "Der laufende Launcher ist eine ältere Version ohne Fernsteuerung: bitte einmal beenden und neu starten."
        );
    }
    Ok(Some(reply))
}

/// Starts the launcher in the tray and waits until it listens.
pub fn start_launcher() -> Result<()> {
    // Inside an AppImage the binary lives in a mount that disappears with this process.
    let exe = match std::env::var_os("APPIMAGE") {
        Some(img) => std::path::PathBuf::from(img),
        None => std::env::current_exe()?,
    };
    let graphical = std::env::var_os("WAYLAND_DISPLAY").is_some();
    if graphical {
        spawn_detached(&exe)?;
    } else if session_env_has_display() {
        // e.g. via SSH: start inside the desktop session (its environment lives in the
        // systemd user manager), detached from this shell.
        let mut cmd = std::process::Command::new("systemd-run");
        cmd.args(["--user", "--collect", "--quiet"]);
        // systemd-run does not pass this process's environment: keep chosen directories
        // and instance (also used by the tests).
        for key in PASS_ENV {
            if let Some(v) = std::env::var_os(key) {
                let mut kv = std::ffi::OsString::from(format!("--setenv={key}="));
                kv.push(v);
                cmd.arg(kv);
            }
        }
        let status = cmd
            .arg(&exe)
            .arg("--tray")
            .stdin(std::process::Stdio::null())
            .status()
            .context("systemd-run")?;
        if !status.success() {
            bail!("Launcher konnte nicht gestartet werden (systemd-run: {status})");
        }
    } else {
        bail!("Keine grafische Sitzung gefunden: Ist der Benutzer am Desktop angemeldet?");
    }
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        if launcher_running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    bail!("Launcher ist nach 20 s nicht bereit")
}

/// Variables handed to a launcher started through systemd-run.
const PASS_ENV: &[&str] = &[
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "RDPC_INSTANCE",
    "RDPC_SECRET_BACKEND",
    "RDPC_NO_TRAY",
    "RDPC_TEST_HEADLESS",
];

fn spawn_detached(exe: &std::path::Path) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--tray")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // SAFETY: setsid is async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().context("Launcher starten")?;
    Ok(())
}

/// The systemd user manager knows a Wayland display (desktop session running).
fn session_env_has_display() -> bool {
    std::process::Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.starts_with("WAYLAND_DISPLAY="))
        })
}

/// Prints a reply and returns the exit code (0 = ok).
fn finish(reply: &str) -> i32 {
    match reply.split_once('\t') {
        Some(("ok", msg)) => {
            println!("{msg}");
            0
        }
        Some((_, msg)) => {
            eprintln!("{msg}");
            1
        }
        None => {
            eprintln!("{reply}");
            1
        }
    }
}

/// `rmc connect <favorite> [--wait[=seconds]]`
pub fn cli_connect(args: &[String]) -> Result<i32> {
    let mut name = None;
    let mut wait = Wait::No;
    for a in args {
        match a.as_str() {
            "--wait" => wait = Wait::Default,
            w if w.starts_with("--wait=") => {
                let secs: u64 = w["--wait=".len()..]
                    .parse()
                    .with_context(|| format!("ungültige Wartezeit: {w}"))?;
                wait = if secs == 0 {
                    Wait::No
                } else {
                    Wait::Secs(secs)
                };
            }
            o if o.starts_with('-') => bail!(
                "unbekannte Option {o} (Sitzungsoptionen gibt es mit: rmc connect --standalone <Favorit> …)"
            ),
            n if name.is_none() => name = Some(n.to_string()),
            n => bail!("überzähliges Argument: {n}"),
        }
    }
    let name = name.context("Aufruf: rmc connect <Favorit> [--wait[=Sekunden]]")?;
    let req = Request::Connect { name, wait };
    let reply = match request(&req)? {
        Some(r) => r,
        None => {
            start_launcher()?;
            request(&req)?.context("Launcher antwortet nicht")?
        }
    };
    Ok(finish(&reply))
}

/// `rmc disconnect <favorite>` / `rmc disconnect --all`
pub fn cli_disconnect(args: &[String]) -> Result<i32> {
    let req = match args {
        [a] if a == "--all" => Request::DisconnectAll,
        [n] if !n.starts_with('-') => Request::Disconnect { name: n.clone() },
        _ => bail!("Aufruf: rmc disconnect <Favorit> | rmc disconnect --all"),
    };
    match request(&req)? {
        Some(r) => Ok(finish(&r)),
        None => {
            println!("Launcher läuft nicht, keine Verbindung offen.");
            Ok(0)
        }
    }
}

/// `rmc status`: JSON on stdout.
pub fn cli_status() -> Result<i32> {
    match request(&Request::Status)? {
        Some(r) => match r.split_once('\t') {
            Some(("ok", json)) => {
                println!("{json}");
                Ok(0)
            }
            _ => Ok(finish(&r)),
        },
        None => {
            println!(
                "{}",
                serde_json::json!({ "launcher": false, "version": env!("CARGO_PKG_VERSION") })
            );
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip() {
        for r in [
            Request::Ping,
            Request::Show,
            Request::Connect {
                name: "Büro PC".into(),
                wait: Wait::Secs(600),
            },
            Request::Connect {
                name: "x".into(),
                wait: Wait::No,
            },
            Request::Connect {
                name: "x".into(),
                wait: Wait::Default,
            },
            Request::Disconnect { name: "x".into() },
            Request::DisconnectAll,
            Request::Status,
        ] {
            assert_eq!(Request::parse(&format!("{}\n", r.to_line())), Ok(r));
        }
        // a check for a running launcher sends nothing: no action
        assert_eq!(Request::parse(""), Ok(Request::Ping));
        assert_eq!(Request::parse("show\n"), Ok(Request::Show));
        assert!(Request::parse("connect\t\t5").is_err());
        assert!(Request::parse("connect\tx\tbald").is_err());
        assert!(Request::parse("reboot").is_err());
    }
}
