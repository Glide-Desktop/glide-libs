//! Blocking D-Bus calls for threads without an async runtime, since zbus 6 only has the async ones.
//!
//! The names follow `zbus::blocking` of zbus 5. Each connection runs on a helper thread of its
//! own, so a served object keeps answering between calls and one that blocks holds up only its own connection. Never wait for a reply inside an interface
//! method: the thread that would read the reply is the one that waits.

pub mod connection;
pub mod fdo;
mod iter;
pub mod proxy;

use std::num::NonZeroUsize;

pub use connection::{Connection, ObjectServer};
pub use futures_lite::future::block_on;
pub use iter::MessageIterator;
pub use proxy::Proxy;
use zbus::DBusError;

fn queue_size(max: usize) -> NonZeroUsize {
    NonZeroUsize::new(max).unwrap_or(NonZeroUsize::MIN)
}

/// The D-Bus name and text of an error another program answered with, or `None` when no answer came.
///
/// zbus gives errors of the standard `org.freedesktop.DBus.Error` names a type of their own, so matching on
/// `MethodError` alone misses them.
#[must_use]
pub fn error_reply(err: &zbus::Error) -> Option<(String, Option<&str>)> {
    match err {
        zbus::Error::MethodError(name, text, _) => Some((name.to_string(), text.as_deref())),
        zbus::Error::FDO(err) => Some((err.name().to_string(), err.description())),
        _ => None,
    }
}
