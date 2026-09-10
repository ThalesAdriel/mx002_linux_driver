use std::env;
use std::process;

/// Stop the process from gaining privileges through execve (setuid, capabilities).
pub fn no_new_privs() {
    unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
}

/// Once USB and uinput are open we no longer need root, so give it up
/// irreversibly, or abort if that fails.
pub fn drop_privileges() {
    if unsafe { libc::geteuid() } != 0 {
        return;
    }

    let (uid, gid) = match (env_id("SUDO_UID"), env_id("SUDO_GID")) {
        (Some(uid), Some(gid)) if uid != 0 && gid != 0 => (uid, gid),
        _ => {
            eprintln!(
                "Warning: running as root. Use the udev rules (see the README) \
                 or sudo so that privileges can be dropped."
            );
            return;
        }
    };

    let ok = unsafe {
        libc::setgroups(0, std::ptr::null()) == 0
            && libc::setgid(gid) == 0
            && libc::setuid(uid) == 0
    };
    if !ok {
        eprintln!("Failed to drop root privileges.");
        process::exit(1);
    }

    // Confirm the switch is irreversible before touching any device data.
    if unsafe { libc::setuid(0) } == 0 || unsafe { libc::geteuid() } != uid {
        eprintln!("Error: root privileges are still recoverable.");
        process::exit(1);
    }
    println!("Dropped privileges to uid={uid} gid={gid}.");
}

fn env_id(name: &str) -> Option<u32> {
    env::var(name).ok()?.parse().ok()
}
