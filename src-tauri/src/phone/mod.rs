//! The person's phone, following along at home.
//!
//! A phone is a second pair of eyes on this Mac: it reads chats and
//! Roost's board, sends a message, and says yes once or no to an ask of
//! Outrein's own. Where the person lets it, it also answers Claude Code and
//! Codex and starts them on a card (roost.rs). It can't change a setting, a
//! rule or a folder, or allow anything for good, because the link has no words
//! for it (`outrein-phone-link`). Off until the person adds a phone. Phones
//! reach the Mac on a network they share, which Tailscale can be, or through a
//! relay once the person turns that on.

mod bag;
pub mod commands;
mod hub;
mod roost;
mod serve;
mod tailscale;
mod view;

pub use hub::listen;
pub use serve::{AnyHost, start};
