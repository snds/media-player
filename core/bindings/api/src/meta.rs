//! The facade list as data, read by the TypeScript generator.

use crate::core_facade;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Method {
    pub name: &'static str,
    pub doc: &'static str,
    pub args: &'static [(&'static str, &'static str)],
    pub returns: &'static str,
    pub is_async_fallible: bool,
}

macro_rules! describe {
    (
        plain { $( $(#[doc = $pd:literal])* fn $p:ident ( $($pa:ident : $pt:tt),* ) -> $pr:tt ; )* }
        async_fallible { $( $(#[doc = $ad:literal])* fn $a:ident ( $($aa:ident : $at:tt),* ) -> $ar:tt ; )* }
    ) => {
        pub const FACADE: &[Method] = &[
            $(Method {
                name: stringify!($p),
                doc: concat!($($pd),*),
                args: &[$((stringify!($pa), stringify!($pt))),*],
                returns: stringify!($pr),
                is_async_fallible: false,
            },)*
            $(Method {
                name: stringify!($a),
                doc: concat!($($ad),*),
                args: &[$((stringify!($aa), stringify!($at))),*],
                returns: stringify!($ar),
                is_async_fallible: true,
            },)*
        ];
    };
}

core_facade!(describe);
