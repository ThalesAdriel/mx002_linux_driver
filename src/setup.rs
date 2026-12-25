//! Installs and removes the driver. Everything it needs is inside the binary.

use std::ffi::{CStr, OsString};
use std::io::{self, IsTerminal};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{env, fs};

use crate::config::DEFAULTS;

const UDEV_RULE: &str = "/etc/udev/rules.d/99-mx002.rules";
const MODULES_CONF: &str = "/etc/modules-load.d/mx002.conf";
const UNIT: &str = "/etc/systemd/user/mx002.service";
const CONFIG: &str = "/etc/mx002.conf";
const GROUP: &str = "mx002";
pub const RELOGIN: &str = "Log out and back in to join the mx002 group.";

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Install,
    Uninstall,
    Purge,
}

impl Action {
    fn flag(self) -> &'static str {
        match self {
            Action::Install => "--install",
            Action::Uninstall => "--uninstall",
            Action::Purge => "--purge",
        }
    }
}

pub fn run(action: Action) -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        let tools = if io::stdin().is_terminal() {
            ["sudo", "pkexec"]
        } else {
            ["pkexec", "sudo"]
        };
        let status = elevate(action, &tools, |command| command.status())?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!("{} did not finish", action.flag()))
        };
    }
    match action {
        Action::Install => install(),
        _ => uninstall(action == Action::Purge),
    }
}

/// Run the action for the settings page, which has no terminal for a password.
pub fn run_from_page(action: Action) -> Result<Output, String> {
    elevate(action, &["pkexec"], |command| {
        command.stdin(Stdio::null()).output()
    })
}

/// The version in `PREFIX/bin`, if the driver is installed there.
pub fn installed_version() -> Option<String> {
    let output = Command::new(prefix().join("bin/mx002"))
        .arg("--version")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().strip_prefix("mx002 ")?.into())
}

fn prefix() -> PathBuf {
    env::var_os("PREFIX")
        .filter(|prefix| !prefix.is_empty())
        .unwrap_or_else(|| "/usr/local".into())
        .into()
}

/// Start this same program as root with the first tool that exists.
fn elevate<T>(
    action: Action,
    tools: &[&str],
    start: impl Fn(&mut Command) -> io::Result<T>,
) -> Result<T, String> {
    let exe = env::current_exe().map_err(|e| format!("finding this program: {e}"))?;
    // Root cannot read the FUSE mount of an AppImage, and an update or removal
    // deletes the file of a running settings page. A copy works in both cases.
    let mounted = env::var_os("APPDIR").is_some_and(|dir| exe.starts_with(dir));
    let copy = if mounted || !exe.exists() {
        Some(TemporaryCopy::new().map_err(|e| format!("copying this program: {e}"))?)
    } else {
        None
    };
    let exe = copy.as_ref().map_or(exe, |copy| copy.0.join("mx002"));

    for tool in tools {
        let mut command = Command::new(tool);
        if let Some(prefix) = env::var_os("PREFIX") {
            let mut variable = OsString::from("PREFIX=");
            variable.push(prefix);
            command.arg("env").arg(variable);
        }
        match start(command.arg(&exe).arg(action.flag())) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => return result.map_err(|e| format!("running {tool}: {e}")),
        }
    }
    Err(format!(
        "{} not found, run {} as root",
        tools.join(" and "),
        action.flag()
    ))
}

struct TemporaryCopy(PathBuf);

impl TemporaryCopy {
    fn new() -> io::Result<Self> {
        let mut template = env::temp_dir().join("mx002-XXXXXX").into_os_string();
        template.push("\0");
        let mut template = template.into_encoded_bytes();
        // mkdtemp picks an unused name and keeps other users out.
        if unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        template.pop();
        let dir = unsafe { OsString::from_encoded_bytes_unchecked(template) };
        let copy = Self(dir.into());
        write(&copy.0.join("mx002"), &fs::read("/proc/self/exe")?, 0o755)?;
        Ok(copy)
    }
}

impl Drop for TemporaryCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Write a sibling and rename it: a running binary cannot be overwritten.
fn write(path: &Path, contents: &[u8], mode: u32) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(dir)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
    fs::write(&temporary, contents)?;
    fs::set_permissions(&temporary, fs::Permissions::from_mode(mode))?;
    fs::rename(&temporary, path)
}

fn put(path: impl AsRef<Path>, contents: &[u8], mode: u32) -> Result<(), String> {
    let path = path.as_ref();
    write(path, contents, mode).map_err(|e| format!("writing {}: {e}", path.display()))
}

fn remove(path: impl AsRef<Path>) -> Result<(), String> {
    let path = path.as_ref();
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            Err(format!("removing {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

fn succeeds(command: &mut Command) -> bool {
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn tool(program: &str, args: &[&str]) -> bool {
    succeeds(Command::new(program).args(args))
}

/// Whoever called sudo or pkexec.
struct User {
    name: String,
    uid: u32,
    gid: u32,
    home: PathBuf,
}

impl User {
    fn caller() -> Option<User> {
        let uid = ["SUDO_UID", "PKEXEC_UID"]
            .iter()
            .find_map(|name| env::var(name).ok()?.parse().ok())
            .filter(|uid| *uid != 0)?;
        let text = |pointer| {
            let text = unsafe { CStr::from_ptr(pointer) };
            text.to_str().ok().map(String::from)
        };
        // Nothing else runs in this process, so the static buffer is safe.
        let entry = unsafe { libc::getpwuid(uid).as_ref() }?;
        Some(User {
            name: text(entry.pw_name)?,
            uid,
            gid: entry.pw_gid,
            home: text(entry.pw_dir)?.into(),
        })
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .uid(self.uid)
            .gid(self.gid)
            .current_dir("/")
            .env("HOME", &self.home)
            .env("XDG_RUNTIME_DIR", format!("/run/user/{}", self.uid));
        command
    }

    fn systemctl(&self, args: &[&str]) -> bool {
        succeeds(self.command("systemctl").arg("--user").args(args))
    }

    fn in_group(&self) -> bool {
        Command::new("id")
            .args(["-nG", &self.name])
            .output()
            .is_ok_and(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .split_whitespace()
                    .any(|group| group == GROUP)
            })
    }
}

fn group_exists() -> bool {
    tool("getent", &["group", GROUP])
}

fn menu_files() -> [PathBuf; 2] {
    let share = prefix().join("share");
    [
        share.join("applications/mx002.desktop"),
        share.join("icons/hicolor/scalable/apps/mx002.svg"),
    ]
}

fn install() -> Result<(), String> {
    let user = User::caller();
    let binary = prefix().join("bin/mx002");
    println!("==> Installing the binary at {}", binary.display());
    let program = fs::read("/proc/self/exe").map_err(|e| format!("reading this program: {e}"))?;
    put(&binary, &program, 0o755)?;
    let [entry, icon] = menu_files();
    put(entry, include_bytes!("../packaging/mx002.desktop"), 0o644)?;
    put(icon, include_bytes!("ui/icon.svg"), 0o644)?;

    println!("==> Creating the {GROUP} group");
    if !group_exists() && !tool("groupadd", &["--system", GROUP]) {
        return Err(format!("could not create the {GROUP} group"));
    }
    let mut relogin = false;
    if let Some(user) = user.as_ref().filter(|user| !user.in_group()) {
        if !tool("usermod", &["-aG", GROUP, &user.name]) {
            return Err(format!("could not add {} to the {GROUP} group", user.name));
        }
        relogin = true;
    }

    println!("==> Installing the udev rules");
    put(
        UDEV_RULE,
        include_bytes!("../packaging/99-mx002.rules"),
        0o644,
    )?;
    put(
        MODULES_CONF,
        include_bytes!("../packaging/mx002-uinput.conf"),
        0o644,
    )?;
    tool("modprobe", &["uinput"]);
    if !tool("udevadm", &["control", "--reload-rules"]) {
        println!("Could not reload the udev rules. Restart the computer to apply them.");
    }
    let usb = ["--subsystem-match=usb", "--attr-match=idVendor=08f2"];
    tool("udevadm", &["trigger", usb[0], usb[1]]);
    tool("udevadm", &["trigger", "--subsystem-match=misc"]);

    if Path::new(CONFIG).exists() {
        println!("==> Keeping {CONFIG}");
    } else {
        println!("==> Installing the example configuration at {CONFIG}");
        put(CONFIG, DEFAULTS.as_bytes(), 0o644)?;
    }

    println!("==> Installing the user service");
    let unit = include_str!("../packaging/mx002.service")
        .replace("/usr/local/bin/mx002", &binary.to_string_lossy());
    put(UNIT, unit.as_bytes(), 0o644)?;
    tool("systemctl", &["daemon-reload"]);
    // The session only gets the group at the next login, so do not start before.
    let enabled = user.is_some_and(|user| {
        user.systemctl(&["daemon-reload"]);
        user.systemctl(&["enable", "mx002.service"])
            && (relogin || user.systemctl(&["restart", "mx002.service"]))
    });

    println!("\nInstalled.\n");
    if !enabled {
        println!("  Start at login:    systemctl --user enable --now mx002");
    }
    println!(
        "  Follow the logs:   journalctl --user -u mx002 -f
  Change settings:   mx002 --configure
  Uninstall:         mx002 --uninstall"
    );
    if relogin {
        println!("\n{RELOGIN}");
    }
    Ok(())
}

fn uninstall(purge: bool) -> Result<(), String> {
    let user = User::caller();
    if let Some(user) = &user {
        if !user.systemctl(&["disable", "--now", "mx002.service"]) {
            println!("Could not stop the service. If it is running: systemctl --user stop mx002");
        }
    }
    remove(prefix().join("bin/mx002"))?;
    for path in menu_files() {
        remove(path)?;
    }
    for path in [UDEV_RULE, MODULES_CONF, UNIT] {
        remove(path)?;
    }
    tool("systemctl", &["daemon-reload"]);
    if let Some(user) = &user {
        user.systemctl(&["daemon-reload"]);
    }
    tool("udevadm", &["control", "--reload-rules"]);
    tool("udevadm", &["trigger"]);
    if !purge {
        println!(
            "Removed. The configuration and the {GROUP} group were kept (--purge removes them)."
        );
        return Ok(());
    }

    remove(CONFIG)?;
    if let Some(user) = &user {
        // As the user, so that a link in their home cannot reach other files.
        let config = user.home.join(".config/mx002.conf");
        if !succeeds(user.command("rm").arg("-f").arg(&config)) {
            return Err(format!("could not remove {}", config.display()));
        }
    }
    if group_exists() && !tool("groupdel", &[GROUP]) {
        return Err(format!("could not remove the {GROUP} group"));
    }
    println!("Removed, along with the configuration and the {GROUP} group.");
    Ok(())
}
