//! Linux network namespace sealing for a launched agent (Unix only).
//!
//! When the kernel allows unprivileged user namespaces, the launcher's seal helper
//! moves the agent into a new user and network namespace whose only interface is
//! loopback. The gateway and egress proxy stay in the host namespace and are reached
//! through local Unix sockets with a tiny relay bound to loopback inside the
//! namespace (see [`crate::relay`]); every other TCP, UDP, DNS, QUIC and ICMP path
//! simply has no route. The launcher falls back to Landlock port pinning when the
//! namespace cannot be created (for example under a restricting container).

use std::io;

/// Enter a new user + network namespace and bring loopback up. `Err` means the
/// namespace was not created; nothing in the calling process has changed then.
#[cfg(target_os = "linux")]
pub fn enter() -> io::Result<()> {
    linux::enter()
}

#[cfg(not(target_os = "linux"))]
pub fn enter() -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "network namespaces are Linux-only"))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io;

    // The crate's audited unsafe sites: raw unshare/uid-map/ioctl calls, each with a
    // SAFETY note.
    #[allow(unsafe_code)]
    pub fn enter() -> io::Result<()> {
        // SAFETY: unshare(2) with two flag bits takes no pointers and affects only the
        // calling process and future children.
        let rc = unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: getuid/getgid take no arguments and cannot fail.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        // The new user namespace starts with no mapping; map the caller's own id to
        // root inside it, which grants CAP_NET_ADMIN over the new network namespace.
        if let Err(e) = std::fs::write("/proc/self/setgroups", "deny") {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
        std::fs::write("/proc/self/uid_map", format!("0 {uid} 1\n"))?;
        std::fs::write("/proc/self/gid_map", format!("0 {gid} 1\n"))?;
        bring_lo_up()
    }

    /// `struct ifreq` from <net/if.h>: a 16-byte name followed by the 24-byte union;
    /// only the short flags member at offset 16 is used.
    #[repr(C)]
    struct IfReq {
        name: [libc::c_char; 16],
        flags: libc::c_short,
        _pad: [u8; 22],
    }

    // The crate's audited unsafe sites: raw socket/ioctl calls, each with a SAFETY note.
    #[allow(unsafe_code)]
    fn bring_lo_up() -> io::Result<()> {
        // SAFETY: a fresh AF_INET datagram socket for the ioctl; no pointers.
        let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut req = IfReq { name: [0; 16], flags: 0, _pad: [0; 22] };
        for (i, b) in b"lo\0".iter().enumerate() {
            req.name[i] = *b as libc::c_char;
        }
        // SAFETY: fd is valid and req is a correctly sized ifreq initialized above.
        if unsafe { libc::ioctl(fd, libc::SIOCGIFFLAGS as _, &mut req) } < 0 {
            let e = io::Error::last_os_error();
            // SAFETY: fd is owned by this function and is not used again.
            unsafe { libc::close(fd) };
            return Err(e);
        }
        req.flags |= (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_short;
        // SAFETY: as above; SIOCSIFFLAGS only reads the name and flags from req.
        let rc = unsafe { libc::ioctl(fd, libc::SIOCSIFFLAGS as _, &req) };
        let e = if rc < 0 { Some(io::Error::last_os_error()) } else { None };
        // SAFETY: fd is owned by this function and is not used again.
        unsafe { libc::close(fd) };
        match e {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
