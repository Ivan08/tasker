use super::{Connection, Protocol, SocketId};
use crate::lang::tr;
use std::io;
use std::net::IpAddr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

impl Connection {
    /// The kernel validates CAP_NET_ADMIN and the exact socket cookie. Never
    /// close a socket by port alone or substitute a signal to its owner.
    pub fn disconnect(&self) -> io::Result<()> {
        if !self.can_disconnect() {
            return Err(io::Error::other(tr(
                "Нужен открытый TCP-сокет с идентификатором ядра",
            )));
        }
        let req = exact_request(self.id, true);
        exchange(&diag_socket()?, &req, |_| {})
    }
}

pub(super) const TCPDIAG_GETSOCK: u16 = 18;
const BY_FAMILY: u16 = 20;
const DESTROY: u16 = 21;

pub(super) fn request(family: i32, protocol: Protocol, destroy: bool) -> [u8; 72] {
    // nlmsghdr (16), inet_diag_req_v2 (8), inet_diag_sockid (48).
    let mut req = [0; 72];
    req[0..4].copy_from_slice(&72u32.to_ne_bytes());
    req[4..6].copy_from_slice(&if destroy { DESTROY } else { BY_FAMILY }.to_ne_bytes());
    let flags: u16 = if destroy { 1 | 4 } else { 1 | 0x300 }; // REQUEST and ACK or DUMP
    req[6..8].copy_from_slice(&flags.to_ne_bytes());
    req[8..12].copy_from_slice(&1u32.to_ne_bytes());
    req[16] = family as u8;
    req[17] = match protocol {
        Protocol::Tcp => libc::IPPROTO_TCP,
        Protocol::Udp => libc::IPPROTO_UDP,
    } as u8;
    if protocol == Protocol::Tcp && !destroy {
        req[18] = 2;
    } // INET_DIAG_INFO
    req[20..24].fill(0xff);
    req
}

pub(super) fn exact_request(id: SocketId, destroy: bool) -> [u8; 72] {
    let family = if id.local.is_ipv4() {
        libc::AF_INET
    } else {
        libc::AF_INET6
    };
    let mut req = request(family, Protocol::Tcp, destroy);
    req[24..26].copy_from_slice(&id.local.port().to_be_bytes());
    req[26..28].copy_from_slice(&id.remote.port().to_be_bytes());
    for (off, addr) in [(28, id.local.ip()), (44, id.remote.ip())] {
        match addr {
            IpAddr::V4(ip) => req[off..off + 4].copy_from_slice(&ip.octets()),
            IpAddr::V6(ip) => req[off..off + 16].copy_from_slice(&ip.octets()),
        }
    }
    req[60..64].copy_from_slice(&id.interface.to_ne_bytes());
    req[64..72].copy_from_slice(&id.cookie.unwrap_or([0xff; 8]));
    if !destroy {
        req[6..8].copy_from_slice(&1u16.to_ne_bytes()); // REQUEST, one exact socket
    }
    req
}

pub(super) fn diag_socket() -> io::Result<OwnedFd> {
    // SAFETY: socket returns a new file descriptor and setsockopt takes a
    // properly sized timeval that stays alive for the call.
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 4);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let timeout = libc::timeval {
            tv_sec: 0,
            tv_usec: 250_000,
        };
        let rc = libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const timeout).cast(),
            size_of_val(&timeout) as _,
        );
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fd)
    }
}

pub(super) fn u16_ne(b: &[u8]) -> u16 {
    u16::from_ne_bytes(b[..2].try_into().unwrap())
}
pub(super) fn u32_ne(b: &[u8]) -> u32 {
    u32::from_ne_bytes(b[..4].try_into().unwrap())
}
pub(super) fn u64_ne(b: &[u8]) -> u64 {
    u64::from_ne_bytes(b[..8].try_into().unwrap())
}
pub(super) fn align(n: usize) -> usize {
    (n + 3) & !3
}

pub(super) fn exchange(fd: &OwnedFd, req: &[u8], mut row: impl FnMut(&[u8])) -> io::Result<()> {
    // SAFETY: request points at exactly req.len() initialized bytes. Netlink
    // connects unaddressed sends to the kernel (port ID 0).
    let sent = unsafe { libc::send(fd.as_raw_fd(), req.as_ptr().cast(), req.len(), 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut data = [0u8; 65536];
    loop {
        // SAFETY: the receive buffer is writable, MSG_TRUNC lets us reject
        // datagrams larger than the provided storage.
        let n = unsafe {
            libc::recv(
                fd.as_raw_fd(),
                data.as_mut_ptr().cast(),
                data.len(),
                libc::MSG_TRUNC,
            )
        };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if n < 16 || n as usize > data.len() {
            return Err(io::Error::other(tr("Неполный ответ INET_DIAG")));
        }
        let buf = &data[..n as usize];

        if response(buf, u16_ne(&req[6..]) == 1, &mut row)? {
            return Ok(());
        }
    }
}

fn response(mut buf: &[u8], single: bool, row: &mut impl FnMut(&[u8])) -> io::Result<bool> {
    while buf.len() >= 16 {
        let len = u32_ne(buf) as usize;
        if len < 16 || len > buf.len() || u16_ne(&buf[6..]) & 0x10 != 0 {
            return Err(io::Error::other(tr("Список сокетов изменился")));
        }
        let payload = &buf[16..len];
        match u16_ne(&buf[4..]) {
            2 | 3 => {
                // NLMSG_ERROR (including ACK) or NLMSG_DONE

                completion(payload)?;
                return Ok(true);
            }
            TCPDIAG_GETSOCK | BY_FAMILY => {
                row(payload);
                if single {
                    return Ok(true);
                }
            }
            _ => {}
        }
        buf = buf.get(align(len)..).unwrap_or_default();
    }

    Ok(false)
}

fn completion(payload: &[u8]) -> io::Result<()> {
    if payload.len() >= 4 {
        let code = u32_ne(payload) as i32;
        if code < 0 {
            return Err(io::Error::from_raw_os_error(code.saturating_neg()));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_lengths_and_interrupted_dumps_are_errors() {
        let mut buf = [0; 16];
        for len in [0u32, 15, 17] {
            buf[..4].copy_from_slice(&len.to_ne_bytes());
            assert!(response(&buf, false, &mut |_| {}).is_err());
        }
        buf[..4].copy_from_slice(&16u32.to_ne_bytes());
        buf[6..8].copy_from_slice(&0x10u16.to_ne_bytes());
        assert!(response(&buf, false, &mut |_| {}).is_err());
    }

    #[test]
    fn multipart_response_checks_kernel_status() {
        let mut buf = [0; 40];
        buf[..4].copy_from_slice(&17u32.to_ne_bytes());
        buf[4..6].copy_from_slice(&BY_FAMILY.to_ne_bytes());
        buf[16] = 68;
        buf[20..24].copy_from_slice(&20u32.to_ne_bytes());
        buf[24..26].copy_from_slice(&3u16.to_ne_bytes());
        let mut rows = vec![];
        assert!(response(&buf, false, &mut |p| rows.push(p[0])).unwrap());
        assert_eq!(rows, [68]);
        buf[36..].copy_from_slice(&(-libc::EPERM).to_ne_bytes());
        let err = response(&buf, false, &mut |_| {}).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EPERM));
        assert!(response(&buf, true, &mut |_| {}).unwrap());
    }
}
