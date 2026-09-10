mod config;
mod physical_device;
mod probe;
mod security;
mod virtual_device;

use std::env;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rusb::Error as RusbError;
use signal_hook::consts::signal::{SIGINT, SIGQUIT, SIGTERM};
use signal_hook::flag::register;

use config::Config;
use physical_device::PhysicalDevice;
use virtual_device::{DeviceDispatcher, Report};

const VID: u16 = 0x08f2;
const PID: u16 = 0x6811;
const SYSTEM_CONFIG: &str = "/etc/mx002.conf";
const MAX_CONSECUTIVE_ERRORS: u32 = 64;
const USAGE: &str = "\
mx002 - user-space driver for the Multilaser MX002 tablet (08f2:6811)

Usage: mx002 [OPTIONS]

  -c, --config PATH  read this configuration file
  -n, --no-config    ignore configuration files and use the defaults
      --probe        sweep the device's SET REPORT combinations
      --list-keys    list the key names the configuration accepts
  -h, --help         show this help
  -V, --version      show the version

Configuration: $XDG_CONFIG_HOME/mx002.conf, ~/.config/mx002.conf or /etc/mx002.conf";

fn main() {
    if let Err(message) = run() {
        eprintln!("mx002: {message}");
        process::exit(1);
    }
}

enum Mode {
    Run,
    Probe,
}

fn run() -> Result<(), String> {
    let mut mode = Mode::Run;
    let mut explicit_config = None;
    let mut skip_config = false;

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
                list_keys();
                return Ok(());
            }
            "--probe" => mode = Mode::Probe,
            "-n" | "--no-config" => skip_config = true,
            "-c" | "--config" => {
                explicit_config = Some(PathBuf::from(args.next().ok_or("--config needs a path")?));
            }
            other => return Err(format!("unknown option: {other:?} (try --help)")),
        }
    }

    let config = match (skip_config, explicit_config) {
        (true, _) => Config::default(),
        (false, Some(path)) => Config::load(&path)?,
        (false, None) => match find_config() {
            Some(path) => {
                println!("Using configuration {}.", path.display());
                Config::load(&path)?
            }
            None => Config::default(),
        },
    };

    security::no_new_privs();
    let device = PhysicalDevice::open(VID, PID)?;
    device.set_full_mode()?;

    if let Mode::Probe = mode {
        security::drop_privileges();
        return probe::run(&device);
    }

    let mut dispatcher = DeviceDispatcher::new(&config)
        .map_err(|e| format!("creating the virtual devices: {e} (is /dev/uinput reachable?)"))?;
    security::drop_privileges();

    let quit = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGQUIT] {
        register(signal, Arc::clone(&quit))
            .map_err(|e| format!("registering signal handlers: {e}"))?;
    }

    println!("The driver is running.");
    let mut report = Report::default();
    let mut errors = 0u32;

    while !quit.load(Ordering::Relaxed) {
        let read = device.read(report.buffer());
        match read {
            Ok(len) => {
                report.set_len(len);
                match dispatcher.dispatch(&report) {
                    Ok(()) => errors = 0,
                    Err(e) => errors = note(errors, format_args!("emitting events: {e}")),
                }
            }
            Err(RusbError::Timeout | RusbError::Interrupted) => continue,
            Err(RusbError::NoDevice | RusbError::NotFound) => {
                return Err("device disconnected".into())
            }
            Err(e) => errors = note(errors, format_args!("reading from the device: {e}")),
        }

        if errors >= MAX_CONSECUTIVE_ERRORS {
            return Err(format!(
                "{MAX_CONSECUTIVE_ERRORS} consecutive errors, giving up"
            ));
        }
    }

    println!("\nThe driver has exited.");
    Ok(())
}

/// Report only the first error of a run so a broken device cannot flood the log.
fn note(errors: u32, message: std::fmt::Arguments<'_>) -> u32 {
    if errors == 0 {
        eprintln!("mx002: {message}");
    }
    errors + 1
}

fn find_config() -> Option<PathBuf> {
    if unsafe { libc::geteuid() } != 0 {
        let user_config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|dir| dir.join("mx002.conf"));

        if let Some(path) = user_config {
            if path.is_file() {
                return Some(path);
            }
        }
    }

    let system = PathBuf::from(SYSTEM_CONFIG);
    if system.is_file() {
        Some(system)
    } else {
        None
    }
}

/// Write to a locked stdout so a closed pipe does not panic.
fn list_keys() {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for code in 0..=0x2ffu16 {
        let name = format!("{:?}", evdev::Key::new(code));
        if !name.starts_with("unknown") && writeln!(out, "{name}").is_err() {
            return;
        }
    }
}
