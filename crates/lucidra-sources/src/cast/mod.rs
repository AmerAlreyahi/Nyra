// SPDX-License-Identifier: GPL-3.0-or-later
//! A film on a TV with Chromecast (docs/specs/cast.md): [`find`] looks for them on the home network while the page
//! is open, [`tv`] speaks to the one chosen, [`serve`] hands it the film. Nothing leaves the home network.
pub mod dns;
#[cfg(any(test, feature = "testing"))]
pub mod fake;
pub mod find;
pub mod serve;
pub mod tv;
pub mod wire;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// A TV that answered.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tv {
    /// Its own, the same after it was off or got another address.
    pub id: String,
    /// What its owner called it: "Living room TV".
    pub name: String,
    /// What it is: "Chromecast Ultra"; empty when it doesn't say.
    pub model: String,
    pub at: SocketAddr,
}

/// This computer's addresses on its networks (not its own loop): the question goes out on each, because the system
/// alone would send it on one of them.
pub fn addresses() -> Vec<Ipv4Addr> {
    let mut all = here();
    all.retain(|a| !a.is_loopback() && !a.is_unspecified());
    all.sort();
    all.dedup();
    all
}

#[cfg(unix)]
fn here() -> Vec<Ipv4Addr> {
    let mut list = std::ptr::null_mut();
    // SAFETY: `list` is filled by the call and freed below, once.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Vec::new();
    }
    let mut all = Vec::new();
    let mut at = list;
    // SAFETY: a list of valid entries ending in null, as the system made it; an AF_INET address is a sockaddr_in.
    unsafe {
        while let Some(one) = at.as_ref() {
            if let Some(addr) = one.ifa_addr.as_ref()
                && i32::from(addr.sa_family) == libc::AF_INET
            {
                let v4 = one.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned();
                all.push(Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr)));
            }
            at = one.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    all
}

/// (the computer's own name stands for all its addresses there)
#[cfg(not(unix))]
fn here() -> Vec<Ipv4Addr> {
    use std::net::ToSocketAddrs;
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let found = (name.as_str(), 0).to_socket_addrs();
    (found.into_iter().flatten())
        .filter_map(|a| match a.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
        .collect()
}

/// The address the other side of a socket goes by: an IPv4 one dressed as IPv6 is the IPv4 one.
pub(crate) fn plain(ip: IpAddr) -> IpAddr {
    ip.to_canonical()
}
