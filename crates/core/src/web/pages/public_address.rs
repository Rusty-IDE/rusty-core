//! Which addresses belong to the public internet.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Whether a page may be read from this address. Everything local is refused: this computer, the home or company network,
/// and the address where cloud computers hand out their keys.
pub fn is_public(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let local = address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_documentation();
    // Those that the standard library cannot name yet: "this network", shared by a provider's customers, for protocols,
    // for measuring, and from 224 on for groups and the future.
    let special = matches!(
        address.octets(),
        [0 | 224.., ..] | [100, 64..=127, ..] | [192, 0, 0, _] | [198, 18 | 19, ..]
    );
    !local && !special
}

/// All public addresses begin with 2 or 3. Some of those only wrap an older address, which could be a local one.
fn is_public_v6(address: Ipv6Addr) -> bool {
    match address.segments() {
        [0x2001, 0 | 0xdb8, ..] | [0x2002, ..] => false,
        [first, ..] => (0x2000..=0x3fff).contains(&first),
    }
}
