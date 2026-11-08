//! One annotation set: writing a type through these macros gives it serde, UniFFI and
//! TypeScript at once, so the three can never list different fields.
//!
//! **Enum cases are append-only (core/01 section 8.2).** UniFFI sends an enum case to Swift
//! and Kotlin as its place in the declaration, counting from 1, not as its Rust
//! discriminant. So a new case goes at the end of its enum, and an existing case is never
//! moved or removed without a MAJOR `CORE_ABI` bump. An enum of plain names (`api_names!`)
//! also states its numbers, with `#[repr(u8)]` or `#[repr(u16)]` and `Case = N` from 1 up,
//! so Swift's raw value and Kotlin's `value` show the same number that crosses the boundary.
//! Enums with fields (`api_enum!`, `api_error!`) can't have raw values in Swift, so for them
//! only the order counts. TypeScript and WebAssembly carry the camelCase name, never a
//! number. `core/scripts/abi-check.py` fails CI when a number doesn't match its place, or
//! when a case moves or goes without a MAJOR bump.

macro_rules! api_record {
    ($(#[$meta:meta])* pub struct $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub struct $name { $($body)* }
    };
}

macro_rules! api_enum {
    // For an enum that carries a secret: no derived `Debug`, so the type writes its own that
    // blanks the secret. Everything that crosses the boundary is the same.
    (@own_debug $(#[$meta:meta])* pub enum $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum $name { $($body)* }
    };
    ($(#[$meta:meta])* pub enum $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum $name { $($body)* }
    };
}

/// An enum of plain names. Becomes a string union in TypeScript.
macro_rules! api_names {
    ($(#[$meta:meta])* pub enum $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum $name { $($body)* }
    };
}

macro_rules! api_error {
    ($(#[$meta:meta])* pub enum $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
        #[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum $name { $($body)* }
    };
}
