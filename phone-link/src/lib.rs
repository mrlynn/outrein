//! What a phone and a Mac say to each other, and the encrypted link they say
//! it over. Both apps use this crate, so neither can drift from the other.
//!
//! The Mac decides everything. A phone can only send what [`ToMac`] and
//! [`Request`] hold: there is no way in them to change a permission, a rule, a
//! folder or a setting, or to allow something for good.

mod invite;
mod proto;
mod relay;
mod wire;
mod words;

pub use invite::Invite;
pub use proto::*;
pub use relay::{relay, usual_relays};
pub use wire::{Error, Receiver, Sender, accept, connect, endpoint, lost, relayed, watch_relays};
pub use words::words;

pub use iroh::endpoint::Connection;
pub use iroh::{Endpoint, EndpointId, SecretKey};
