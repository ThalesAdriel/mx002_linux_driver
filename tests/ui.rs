//! Talks HTTP to `mx002 --configure`, with stand-ins for xrandr and systemctl.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{fs, thread};

struct Page {
    child: Child,
    home: PathBuf,
    host: String,
    base: String,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Page {
    fn open(name: &str) -> Page {
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ui-{name}"));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("bin")).unwrap();
        for (tool, script) in [
            ("xrandr", "echo 'DP-1 connected 1920x1080+0+0'"),
            ("systemctl", "echo \"$*\" >> \"$HOME/systemctl.log\""),
            (
                "pkexec",
                "echo \"$*\" > \"$HOME/pkexec.log\"; exec /bin/sh \"$HOME/answer\"",
            ),
        ] {
            let path = home.join("bin").join(tool);
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_mx002"))
            .arg("--configure")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("PATH", home.join("bin"))
            .env("PREFIX", home.join("prefix"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().split_once("http://").unwrap().1;
        let (host, base) = address.split_at(address.find('/').unwrap());
        Page {
            child,
            home,
            host: host.into(),
            base: base.into(),
        }
    }

    fn raw(&self, request: &[u8]) -> String {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream.write_all(request).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply
    }

    fn get(&self, path: &str) -> String {
        self.raw(format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.host).as_bytes())
    }

    fn save(&self, text: &str) -> String {
        let (base, host, size) = (&self.base, &self.host, text.len());
        self.raw(
            format!("POST {base}config HTTP/1.1\r\nHost: {host}\r\nContent-Length: {size}\r\n\r\n{text}")
                .as_bytes(),
        )
    }

    fn post(&self, path: &str) -> String {
        let (base, host) = (&self.base, &self.host);
        self.raw(format!("POST {base}{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
    }

    fn file(&self) -> PathBuf {
        self.home.join("config/mx002.conf")
    }
}

fn body(reply: &str) -> &str {
    assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"), "{reply}");
    reply.split_once("\r\n\r\n").unwrap().1
}

#[test]
fn serves_the_page_and_its_data() {
    let page = Page::open("serves");
    for (path, expected) in [
        ("", "<title>Configurações do tablet MX002</title>"),
        ("style.css", "--radius:"),
        ("app.js", "'use strict'"),
        ("theme.js", "'use strict'"),
        ("lang.js", "'use strict'"),
        ("icon.svg", "<svg"),
        ("defaults", "button.0  = KEY_TAB"),
        ("keys", "\nKEY_ENTER\n"),
        ("screens", "DP-1 connected"),
        ("path", "config/mx002.conf"),
    ] {
        let reply = page.get(&format!("{}{path}", page.base));
        assert!(body(&reply).contains(expected), "{path}");
        assert!(reply.contains("Content-Security-Policy: default-src 'self'"));
    }
}

#[test]
fn saves_and_restarts_the_service() {
    let page = Page::open("saves");
    let text = "# mine\nbutton.0 = KEY_A\n";
    assert!(body(&page.save(text)).contains("driver reiniciou"));
    assert_eq!(fs::read_to_string(page.file()).unwrap(), text);
    assert_eq!(body(&page.get(&format!("{}config", page.base))), text);
    assert_eq!(
        fs::read_to_string(page.home.join("systemctl.log")).unwrap(),
        "--user --quiet is-active mx002.service\n--user --quiet restart mx002.service\n"
    );
    assert_eq!(fs::read_dir(page.home.join("config")).unwrap().count(), 1);
}

#[test]
fn an_invalid_configuration_never_reaches_the_file() {
    let page = Page::open("invalid");
    page.save("button.0 = KEY_A\n");
    for (text, message) in [
        ("\nbutton.0 = KEY_NOPE\n", "line 2: unknown key"),
        ("pressure_scale = 65\n", "out of range"),
        ("screen = 9999x9999\n", "does not fit"),
    ] {
        let reply = page.save(text);
        assert!(reply.starts_with("HTTP/1.1 422 "), "{reply}");
        assert!(reply.contains(message), "{reply}");
    }
    assert!(page.save(&"#".repeat(70_000)).starts_with("HTTP/1.1 413 "));
    assert_eq!(
        fs::read_to_string(page.file()).unwrap(),
        "button.0 = KEY_A\n"
    );
}

#[test]
fn a_symlinked_file_stays_a_symlink() {
    let page = Page::open("symlink");
    fs::create_dir_all(page.home.join("config")).unwrap();
    let dotfile = page.home.join("dotfile");
    fs::write(&dotfile, "").unwrap();
    symlink(&dotfile, page.file()).unwrap();
    body(&page.save("button.0 = KEY_A\n"));
    assert!(page.file().is_symlink());
    assert_eq!(fs::read_to_string(dotfile).unwrap(), "button.0 = KEY_A\n");
}

#[test]
fn strangers_get_nothing() {
    let page = Page::open("strangers");
    let base = &page.base;
    let mut wrong_key = base.clone();
    wrong_key.replace_range(1..5, "zzzz");
    for path in [
        "/",
        "/config",
        "/admin",
        &format!("{wrong_key}config"),
        &format!("{base}../../etc/passwd"),
        &format!("{base}mx002.conf"),
    ] {
        let reply = page.get(path);
        assert!(reply.starts_with("HTTP/1.1 404 "), "{path}: {reply}");
        assert!(!reply.contains(base), "the key leaked: {reply}");
    }
    // DNS rebinding: right address, somebody else's name.
    for method in ["GET", "POST"] {
        let request = format!("{method} {base}config HTTP/1.1\r\nHost: evil.example\r\n\r\n");
        assert!(page.raw(request.as_bytes()).starts_with("HTTP/1.1 404 "));
    }
    assert!(!page.file().exists());
}

#[test]
fn survives_garbage_and_idle_connections() {
    let page = Page::open("garbage");
    let idle: Vec<_> = (0..20)
        .map(|_| TcpStream::connect(&page.host).unwrap())
        .collect();
    let host = &page.host;
    let base = &page.base;
    let huge = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(100_000));
    for request in [
        &b""[..],
        b"\r\n\r\n",
        b"\xff\xfe\x00\r\n\r\n",
        b"GET",
        huge.as_bytes(),
        format!("POST {base}config HTTP/1.1\r\nHost: {host}\r\nContent-Length: 50\r\n\r\nshort")
            .as_bytes(),
        format!("POST {base}config HTTP/1.1\r\nHost: {host}\r\nContent-Length: -1\r\n\r\n")
            .as_bytes(),
    ] {
        let mut stream = TcpStream::connect(host).unwrap();
        let _ = stream.write_all(request);
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = stream.read_to_end(&mut Vec::new());
    }
    thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| body(&page.get(base)).len());
        }
    });
    assert!(!page.file().exists());
    drop(idle);
}

#[test]
fn installs_and_removes_through_pkexec() {
    let page = Page::open("manage");
    let version = env!("CARGO_PKG_VERSION");
    let driver = format!("{}driver", page.base);
    assert_eq!(body(&page.get(&driver)), format!("\n{version}"));
    fs::create_dir_all(page.home.join("prefix/bin")).unwrap();
    symlink(
        env!("CARGO_BIN_EXE_mx002"),
        page.home.join("prefix/bin/mx002"),
    )
    .unwrap();
    assert_eq!(body(&page.get(&driver)), format!("{version}\n{version}"));

    for (action, answer, status, message) in [
        ("install", "echo Installed.", "200", "Driver instalado."),
        (
            "install",
            "echo Log out and back in to join the mx002 group.",
            "200",
            "Saia da sessão",
        ),
        ("uninstall", "", "200", "A configuração foi mantida"),
        ("purge", "", "200", "Driver e configuração removidos"),
        ("purge", "echo disk full >&2; exit 1", "500", "disk full"),
        ("install", "exit 126", "500", "cancelada"),
    ] {
        fs::write(page.home.join("answer"), answer).unwrap();
        let reply = page.post(action);
        assert!(reply.starts_with(&format!("HTTP/1.1 {status} ")), "{reply}");
        assert!(reply.contains(message), "{reply}");
        let expected = format!(
            "env PREFIX={} {} --{action}\n",
            page.home.join("prefix").display(),
            env!("CARGO_BIN_EXE_mx002")
        );
        assert_eq!(
            fs::read_to_string(page.home.join("pkexec.log")).unwrap(),
            expected
        );
    }
    // Only a POST may change the system.
    assert!(page
        .get(&format!("{}install", page.base))
        .starts_with("HTTP/1.1 404 "));
}

#[test]
fn ends_after_the_last_page_closes() {
    let mut page = Page::open("closes");
    let hold = || {
        let mut stream = TcpStream::connect(&page.host).unwrap();
        let (base, host) = (&page.base, &page.host);
        write!(stream, "GET {base}alive HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut start = [0; 15];
        stream.read_exact(&mut start).unwrap();
        assert_eq!(&start, b"HTTP/1.1 200 OK");
        stream
    };
    let (first, second) = (hold(), hold());
    drop(first);
    thread::sleep(Duration::from_secs(11));
    assert!(page.child.try_wait().unwrap().is_none(), "a page was open");
    drop(second);
    thread::sleep(Duration::from_secs(12));
    assert!(page.child.try_wait().unwrap().is_some(), "still running");
}
