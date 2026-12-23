use std::env;

/// Stop the process from gaining privileges through execve (setuid, capabilities).
pub fn no_new_privs() {
    unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
}

/// Once USB and uinput are open we no longer need root, so give it up
/// irreversibly, or abort if that fails.
pub fn drop_privileges() -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Ok(());
    }
    let id = |name| env::var(name).ok()?.parse().ok().filter(|id| *id != 0);
    let (Some(uid), Some(gid)) = (id("SUDO_UID"), id("SUDO_GID")) else {
        eprintln!(
            "Warning: running as root. Use the udev rules (see the README) \
             or sudo so that privileges can be dropped."
        );
        return Ok(());
    };

    let dropped = unsafe {
        libc::setgroups(0, std::ptr::null()) == 0
            && libc::setgid(gid) == 0
            && libc::setuid(uid) == 0
    };
    if !dropped {
        return Err("failed to drop root privileges".into());
    }
    // Confirm the switch is irreversible before touching any device data.
    if unsafe { libc::setuid(0) == 0 || libc::geteuid() != uid } {
        return Err("root privileges are still recoverable".into());
    }
    println!("Dropped privileges to uid={uid} gid={gid}.");
    Ok(())
}
