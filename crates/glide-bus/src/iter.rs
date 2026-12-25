use futures_lite::{Stream, StreamExt};
use zbus::runtime::AsyncDrop;
use zbus::{MessageStream, OwnedMatchRule, Result};

use crate::{Connection, block_on, queue_size};

/// A stream read by blocking on it; dropping it removes its match rule from the bus.
#[derive(Debug)]
pub struct Blocking<S: AsyncDrop>(Option<S>);

impl<S: AsyncDrop> Blocking<S> {
    pub(crate) const fn new(stream: S) -> Self {
        Self(Some(stream))
    }
}

impl<S: AsyncDrop + Stream + Unpin> Iterator for Blocking<S> {
    type Item = S::Item;

    fn next(&mut self) -> Option<S::Item> {
        block_on(self.0.as_mut()?.next())
    }
}

impl<S: AsyncDrop> Drop for Blocking<S> {
    fn drop(&mut self) {
        if let Some(stream) = self.0.take() {
            block_on(stream.async_drop());
        }
    }
}

pub type MessageIterator = Blocking<MessageStream>;

impl MessageIterator {
    pub fn for_match_rule<R>(rule: R, connection: &Connection, max_queued: Option<usize>) -> Result<Self>
    where
        R: TryInto<OwnedMatchRule>,
        R::Error: Into<zbus::Error>,
    {
        let max_queued = max_queued.map(queue_size);
        block_on(MessageStream::for_match_rule(rule, connection.inner(), max_queued)).map(Self::new)
    }
}

impl From<Connection> for MessageIterator {
    fn from(connection: Connection) -> Self {
        Self::new(MessageStream::from(connection.into_inner()))
    }
}

impl From<&Connection> for MessageIterator {
    fn from(connection: &Connection) -> Self {
        Self::from(connection.clone())
    }
}
