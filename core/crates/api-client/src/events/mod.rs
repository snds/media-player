//! The server's event channel (CORE-022, over SRV-022's `GET /api/v1/events`).
//!
//! - [`decode`]: one text message to a [`ReceivedEvent`], tolerant of types and fields it
//!   doesn't know, and safe on bad input.
//! - [`socket`]: one WebSocket connection, signed in with the bearer token or a ticket.
//! - [`channel`]: the manager that keeps it open on its own thread, reconnecting with capped,
//!   jittered waits, and stopping for good after a sign-out or a replaced connection.
//!
//! WebAssembly hosts open the WebSocket themselves (a browser has its own) and pass each
//! text message to the facade, which uses [`decode_event`] the same way.
//!
//! The full write-up is `core/docs/event-channel.md`.

pub mod channel;
pub mod decode;
pub mod socket;

pub use channel::{
    ChannelAuth, ChannelSettings, ChannelState, ChannelStop, EventChannel, EventSink,
    PullOnWatchState, StopReason, Timing, close_code,
};
pub use decode::{
    DecodeError, LiveEvent, MAX_EVENT_BYTES, READS_VERSION, ReceivedEvent, decode_event,
};
pub use socket::{EventSocket, MAX_CLIENT_MESSAGE, OpenError, SignIn};
