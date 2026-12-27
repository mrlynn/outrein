//! The person's phone, following along at home.
//!
//! A phone is a second pair of eyes on this Mac: it reads chats, sends a
//! message, and says yes once or no to an ask. It can't change a setting, a
//! rule or a folder, or allow anything for good, because the link has no words
//! for it (`outrein-phone-link`). Off until the person adds a phone. Nothing
//! goes through a server: phones reach the Mac only on a network they share.

pub mod commands;
mod hub;
mod serve;
mod view;

pub use hub::listen;
pub use serve::start;
