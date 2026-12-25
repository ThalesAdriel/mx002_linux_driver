mod config;
mod physical_device;
mod probe;
mod security;
mod setup;
mod ui;
mod virtual_device;

use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rusb::Error as RusbError;

use config::Config;
use physical_device::{PhysicalDevice, REPORT_BYTES};
use setup::Action;
use virtual_device::DeviceDispatcher;

const READ_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_CONSECUTIVE_ERRORS: u32 = 64;
const USAGE: &str = "\
mx002 - user-space driver for the Multilaser MX002 tablet (08f2:6811)

Usage: mx002 [OPTIONS]

  -c, --config PATH  read this configuration file
  -n, --no-config    ignore configuration files and use the defaults
      --configure    install, configure or remove the driver in the browser
      --install      install or update the driver from this executable
      --uninstall    remove the driver and keep the configuration
      --purge        remove the driver, the configuration and the mx002 group
      --probe        sweep the device's SET REPORT combinations
      --list-keys    list the key names the configuration accepts
  -h, --help         show this help
  -V, --version      show the version

Configuration: $XDG_CONFIG_HOME/mx002.conf, ~/.config/mx002.conf or /etc/mx002.conf";

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn quit(_signal: libc::c_int) {
    QUIT.store(true, Ordering::Relaxed);
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("mx002: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (mut probing, mut configuring, mut skip_config) = (false, false, false);
    let mut explicit_config = None;
    let mut action = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("mx002 {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--list-keys" => {
                // A closed pipe is not worth a panic, so ignore the result.
                let _ = std::io::stdout().write_all(key_names().as_bytes());
                return Ok(());
            }
            "--probe" => probing = true,
            "--configure" => configuring = true,
            "--install" => action = Some(Action::Install),
            "--uninstall" => action = Some(Action::Uninstall),
            "--purge" => action = Some(Action::Purge),
            "-n" | "--no-config" => skip_config = true,
            "-c" | "--config" => {
                explicit_config = Some(PathBuf::from(args.next().ok_or("--config needs a path")?));
            }
            other => return Err(format!("unknown option: {other:?} (try --help)")),
        }
    }
    if let Some(action) = action {
        return setup::run(action);
    }
    if configuring {
        return ui::run(explicit_config);
    }

    let explicit = explicit_config.is_some();
    let config = match explicit_config.or_else(find_config) {
        Some(path) if !skip_config => {
            if !explicit {
                println!("Using configuration {}.", path.display());
            }
            Config::load(&path)?
        }
        _ => Config::parse("")?,
    };

    security::no_new_privs();
    let device = PhysicalDevice::open()?;
    device.set_full_mode()?;
    if probing {
        security::drop_privileges()?;
        return probe::run(&device);
    }

    let mut dispatcher = DeviceDispatcher::new(config)
        .map_err(|e| format!("creating the virtual devices: {e} (is /dev/uinput reachable?)"))?;
    security::drop_privileges()?;
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGQUIT] {
        unsafe { libc::signal(signal, quit as extern "C" fn(_) as libc::sighandler_t) };
    }

    println!("The driver is running.");
    let mut buffer = [0; REPORT_BYTES];
    let mut errors = 0;
    while !QUIT.load(Ordering::Relaxed) {
        let failure = match device.read(&mut buffer, READ_TIMEOUT) {
            Ok(report) => dispatcher
                .dispatch(report)
                .map_err(|e| format!("emitting events: {e}")),
            Err(RusbError::Timeout | RusbError::Interrupted) => continue,
            Err(RusbError::NoDevice | RusbError::NotFound) => {
                return Err("device disconnected".into())
            }
            Err(e) => Err(format!("reading from the device: {e}")),
        };
        let Err(message) = failure else {
            errors = 0;
            continue;
        };
        // Report only the first error of a run so a broken device cannot flood the log.
        if errors == 0 {
            eprintln!("mx002: {message}");
        }
        errors += 1;
        if errors >= MAX_CONSECUTIVE_ERRORS {
            return Err(format!(
                "{MAX_CONSECUTIVE_ERRORS} consecutive errors, giving up"
            ));
        }
    }
    println!("\nThe driver has exited.");
    Ok(())
}

fn user_config() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("mx002.conf"))
}

fn find_config() -> Option<PathBuf> {
    let root = unsafe { libc::geteuid() } == 0;
    let user = if root { None } else { user_config() };
    [user, Some("/etc/mx002.conf".into())]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
}

fn key_names() -> String {
    (0..=0x2ff)
        .map(|code| format!("{:?}\n", evdev::Key::new(code)))
        .filter(|name| !name.starts_with("unknown"))
        .collect()
}
