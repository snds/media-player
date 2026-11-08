//! The server's own networking. Today that's one thing: advertising the server on the local network
//! with mDNS and DNS-SD ([`advertise`], SRV-024), so apps find it without typing an address.
//!
//! Port mapping, certificates and the iroh endpoint (plan 01 section 5.1) will live here too.

pub mod advertise;
pub mod dns;

pub use advertise::{
    Advert, Facts, MDNS_GROUP, SERVICE_TYPE, TXT_KEYS, Timing, advertise, lan_ipv4,
    multicast_socket,
};
