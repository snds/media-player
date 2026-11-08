//! Which addresses count as one caller for limits and lockouts (SRV-262).
//!
//! One IPv6 home or phone line is usually handed a whole /64, so a client can pick a fresh address
//! for every request at no cost. Counting each address alone would let it dodge every limit per
//! address. So an IPv6 address counts as its /64, the way an IPv4 address behind a home router counts
//! as that router's one address. IPv4 stays one address each, and an IPv4 address written as IPv6
//! (`::ffff:a.b.c.d`) is that IPv4 address.

use std::net::{IpAddr, Ipv6Addr};

/// The name a limit or lockout counts `address` under.
///
/// - IPv4: the address itself, such as `203.0.113.9`.
/// - IPv4 mapped into IPv6 (`::ffff:203.0.113.9`): the IPv4 address, `203.0.113.9`.
/// - Other IPv6: its /64, such as `2001:db8:1:2::/64` for `2001:db8:1:2:a:b:c:d`.
/// - Anything that isn't an address (`unknown`, when there's no socket): left as it is.
pub fn address_group(address: &str) -> String {
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.to_string(),
        Ok(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = v6.segments();
                let network = Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0);
                format!("{network}/64")
            }
        },
        Err(_) => address.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::address_group;

    #[test]
    fn two_addresses_in_one_slash_64_are_one_caller() {
        assert_eq!(
            address_group("2001:db8:1:2::1"),
            address_group("2001:db8:1:2:ffff:ffff:ffff:ffff")
        );
        assert_eq!(address_group("2001:db8:1:2:a:b:c:d"), "2001:db8:1:2::/64");
    }

    #[test]
    fn addresses_in_different_slash_64s_are_different_callers() {
        assert_ne!(
            address_group("2001:db8:1:2::1"),
            address_group("2001:db8:1:3::1")
        );
        assert_ne!(address_group("2001:db8::1"), address_group("2001:db9::1"));
    }

    #[test]
    fn ipv4_stays_one_address_each() {
        assert_eq!(address_group("203.0.113.9"), "203.0.113.9");
        assert_ne!(address_group("203.0.113.9"), address_group("203.0.113.10"));
    }

    #[test]
    fn mapped_ipv4_is_the_ipv4_address() {
        assert_eq!(address_group("::ffff:203.0.113.9"), "203.0.113.9");
        assert_eq!(
            address_group("::ffff:203.0.113.9"),
            address_group("203.0.113.9")
        );
    }

    #[test]
    fn something_that_is_not_an_address_is_left_alone() {
        assert_eq!(address_group("unknown"), "unknown");
    }
}
