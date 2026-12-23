//! Settings page: a tiny HTTP server for one user on the loopback interface.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use crate::config::{Config, DEFAULTS, MAX_FILE_BYTES};

const TIMEOUT: Option<Duration> = Some(Duration::from_secs(10));
const MAX_HEAD_BYTES: u64 = 16 * 1024;
const MAX_DRAIN_BYTES: u64 = 1024 * 1024;
const TEXT: &str = "text/plain";
const NOT_FOUND: &str = "<!doctype html><html lang=pt-BR><meta charset=utf-8>\
<meta name=viewport content='width=device-width'><title>Página não encontrada</title>\
<h1>Página não encontrada</h1><p>Abra o endereço que o <code>mx002 --configure</code> mostrou.";

type Reply = (&'static str, &'static str, String);

struct Server {
    target: PathBuf,
    host: String,
    /// "/<random key>/": other local users and web pages cannot guess it.
    base: String,
}

pub fn run(explicit: Option<PathBuf>) -> Result<(), String> {
    if unsafe { libc::geteuid() } == 0 {
        return Err("run --configure as your own user, not as root".into());
    }
    let target = explicit
        .or_else(crate::user_config)
        .ok_or("no home directory, use --config PATH")?;
    let start = || {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let mut key = [0; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut key)?;
        let host = listener.local_addr()?.to_string();
        Ok((listener, host, u128::from_ne_bytes(key)))
    };
    let (listener, host, key) =
        start().map_err(|e: io::Error| format!("starting the settings page: {e}"))?;
    let base = format!("/{key:032x}/");
    let url = format!("http://{host}{base}");

    println!("Settings page: {url}\nPress Ctrl+C to close it.");
    let _ = Command::new("xdg-open")
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    let server = Arc::new(Server { target, host, base });
    for stream in listener.incoming().flatten() {
        let server = Arc::clone(&server);
        // A browser may hold idle connections open, so each one gets a thread.
        let _ = std::thread::Builder::new().spawn(move || server.serve(stream));
    }
    Ok(())
}

impl Server {
    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(TIMEOUT)?;
        stream.set_write_timeout(TIMEOUT)?;
        let (status, kind, body) = self.answer(&stream)?;
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
             Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; \
             base-uri 'none'; form-action 'none'\r\n\
             Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\r\n{body}",
            body.len()
        )
    }

    fn answer(&self, stream: &TcpStream) -> io::Result<Reply> {
        let mut reader = BufReader::new(stream);
        let mut head = reader.by_ref().take(MAX_HEAD_BYTES);
        let mut request = String::new();
        head.read_line(&mut request)?;
        let (mut host, mut length) = (String::new(), 0);
        loop {
            let mut line = String::new();
            if head.read_line(&mut line)? == 0 {
                return Ok(("400 Bad Request", TEXT, "Incomplete request.".into()));
            }
            match line.trim_end().split_once(':') {
                Some((name, value)) if name.eq_ignore_ascii_case("host") => {
                    host = value.trim().into()
                }
                Some((name, value)) if name.eq_ignore_ascii_case("content-length") => {
                    length = value.trim().parse().unwrap_or(u64::MAX)
                }
                Some(_) => {}
                None => break,
            }
        }

        let mut words = request.split(' ');
        let (method, path) = (words.next(), words.next().unwrap_or(""));
        // The Host check stops DNS rebinding.
        let page = path.strip_prefix(&self.base).filter(|_| host == self.host);
        let ok = |kind, body: &str| Ok(("200 OK", kind, body.into()));
        match (method, page) {
            (Some("GET"), Some("")) => ok("text/html", include_str!("ui/index.html")),
            (Some("GET"), Some("style.css")) => ok("text/css", include_str!("ui/style.css")),
            (Some("GET"), Some("app.js")) => ok("text/javascript", include_str!("ui/app.js")),
            (Some("GET"), Some("icon.svg")) => ok("image/svg+xml", include_str!("ui/icon.svg")),
            (Some("GET"), Some("defaults")) => ok(TEXT, DEFAULTS),
            (Some("GET"), Some("keys")) => ok(TEXT, &crate::key_names()),
            (Some("GET"), Some("path")) => ok(TEXT, &self.target.to_string_lossy()),
            (Some("GET"), Some("screens")) => {
                let output = Command::new("xrandr").arg("--query").output();
                let text = output.map(|o| o.stdout).unwrap_or_default();
                ok(TEXT, &String::from_utf8_lossy(&text))
            }
            (Some("GET"), Some("config")) => Ok(match self.current() {
                Ok(text) => ("200 OK", TEXT, text),
                Err(e) => ("500 Internal Server Error", TEXT, e.to_string()),
            }),
            (Some("POST"), Some("config")) if length > MAX_FILE_BYTES => {
                // Closing with unread data resets the connection and loses the reply.
                io::copy(
                    &mut reader.take(length.min(MAX_DRAIN_BYTES)),
                    &mut io::sink(),
                )?;
                let message = format!("O arquivo passaria de {MAX_FILE_BYTES} bytes.");
                Ok(("413 Content Too Large", TEXT, message))
            }
            (Some("POST"), Some("config")) => {
                let mut text = vec![0; length as usize];
                reader.read_exact(&mut text)?;
                Ok(self.save(&text))
            }
            _ => Ok(("404 Not Found", "text/html", NOT_FOUND.into())),
        }
    }

    /// The user's file, or whatever the driver reads while there is none.
    fn current(&self) -> io::Result<String> {
        let system = || crate::find_config().map(fs::read_to_string);
        match fs::read_to_string(&self.target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                system().unwrap_or_else(|| Ok(DEFAULTS.into()))
            }
            result => result,
        }
    }

    fn save(&self, text: &[u8]) -> Reply {
        let checked = std::str::from_utf8(text)
            .map_err(|e| e.to_string())
            .and_then(Config::parse);
        if let Err(message) = checked {
            return ("422 Unprocessable Content", TEXT, message);
        }
        if let Err(e) = self.replace(text) {
            let message = format!("Não foi possível gravar {}: {e}.", self.target.display());
            return ("500 Internal Server Error", TEXT, message);
        }
        ("200 OK", TEXT, self.restart_service().into())
    }

    /// Write a sibling and rename it, so the driver never sees half a file.
    fn replace(&self, text: &[u8]) -> io::Result<()> {
        // Follow a symlinked dotfile instead of replacing the link.
        let target = fs::canonicalize(&self.target).unwrap_or_else(|_| self.target.clone());
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut temporary = target.clone().into_os_string();
        temporary.push(".new");
        fs::write(&temporary, text)?;
        fs::rename(&temporary, &target)
    }

    fn restart_service(&self) -> &'static str {
        let systemctl = |action| {
            Command::new("systemctl")
                .args(["--user", "--quiet", action, "mx002.service"])
                .status()
                .is_ok_and(|status| status.success())
        };
        // The service only reads the default path.
        if crate::user_config().as_ref() != Some(&self.target) || !systemctl("is-active") {
            "Salvo. Inicie ou reinicie o driver para usar as novas configurações."
        } else if systemctl("restart") {
            "Salvo. O driver reiniciou com as novas configurações."
        } else {
            "Salvo, mas o driver não reiniciou. Veja: systemctl --user status mx002"
        }
    }
}
