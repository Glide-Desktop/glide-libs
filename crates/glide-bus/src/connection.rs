use std::time::Duration;

use serde::Serialize;
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::names::{BusName, InterfaceName, MemberName, OwnedUniqueName, WellKnownName};
use zbus::object_server::{Interface, InterfaceRef};
use zbus::wire::DynamicType;
use zbus::{Address, Error, Message, ObjectPath, Result};

use crate::{block_on, queue_size};

/// Connects on a thread of its own, so that the connection gets a runtime of its own.
///
/// zbus builds a connection on the runtime of the `block_on` it is in, and otherwise on one that the whole process
/// shares: there, one handler that blocks would stop every other connection, timeouts included. Not `zbus::block_on`:
/// where any crate turns on zbus' `tokio` feature, that is a Tokio runtime which stands still once the call returns.
fn connect<F>(connecting: F) -> Result<zbus::Connection>
where
    F: Future<Output = Result<zbus::Connection>> + Send,
{
    std::thread::scope(|scope| {
        let connected = std::thread::Builder::new()
            .name("glide-bus-connect".to_owned())
            .spawn_scoped(scope, || zruntime::block_on(connecting))?;
        connected.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[derive(Debug)]
#[must_use]
pub struct Builder<'a>(zbus::connection::Builder<'a>);

// zbus reports a bad name or path from `build`; the setters stay fallible to chain like they did in zbus 5.
#[allow(clippy::unnecessary_wraps)]
impl<'a> Builder<'a> {
    pub fn session() -> Result<Self> {
        Ok(Self(zbus::connection::Builder::session()))
    }

    pub fn system() -> Result<Self> {
        Ok(Self(zbus::connection::Builder::system()))
    }

    pub fn address<A>(address: A) -> Result<Self>
    where
        A: TryInto<Address>,
        A::Error: Into<Error>,
    {
        Ok(Self(zbus::connection::Builder::address(address)))
    }

    pub fn name<W>(self, name: W) -> Result<Self>
    where
        W: TryInto<WellKnownName<'a>>,
        W::Error: Into<Error>,
    {
        Ok(Self(self.0.name(name)))
    }

    pub fn serve_at<P, I>(self, path: P, interface: I) -> Result<Self>
    where
        I: Interface,
        P: TryInto<ObjectPath<'a>>,
        P::Error: Into<Error>,
    {
        Ok(Self(self.0.serve_at(path, interface)))
    }

    pub fn allow_name_replacements(self, allow: bool) -> Self {
        Self(self.0.allow_name_replacements(allow))
    }

    pub fn replace_existing_names(self, replace: bool) -> Self {
        Self(self.0.replace_existing_names(replace))
    }

    pub fn max_queued(self, max: usize) -> Self {
        Self(self.0.max_queued(queue_size(max)))
    }

    pub fn method_timeout(self, timeout: Duration) -> Self {
        Self(self.0.method_timeout(timeout))
    }

    pub fn build(self) -> Result<Connection> {
        connect(self.0.build()).map(Connection)
    }
}

#[derive(Debug, Clone)]
#[must_use = "dropping a `Connection` closes it"]
pub struct Connection(zbus::Connection);

impl From<zbus::Connection> for Connection {
    fn from(connection: zbus::Connection) -> Self {
        Self(connection)
    }
}

impl Connection {
    pub fn session() -> Result<Self> {
        connect(zbus::Connection::session()).map(Self)
    }

    pub fn system() -> Result<Self> {
        connect(zbus::Connection::system()).map(Self)
    }

    pub const fn inner(&self) -> &zbus::Connection {
        &self.0
    }

    pub fn into_inner(self) -> zbus::Connection {
        self.0
    }

    #[must_use]
    pub fn unique_name(&self) -> Option<&OwnedUniqueName> {
        self.0.unique_name()
    }

    #[must_use]
    pub fn object_server(&self) -> ObjectServer {
        ObjectServer(self.0.object_server().clone())
    }

    pub fn send(&self, message: &Message) -> Result<()> {
        block_on(self.0.send(message))
    }

    pub fn call_method<'d, 'p, 'i, 'm, D, P, I, M, B>(
        &self, destination: Option<D>, path: P, interface: Option<I>, method: M, body: &B,
    ) -> Result<Message>
    where
        D: TryInto<BusName<'d>>,
        P: TryInto<ObjectPath<'p>>,
        I: TryInto<InterfaceName<'i>>,
        M: TryInto<MemberName<'m>>,
        D::Error: Into<Error>,
        P::Error: Into<Error>,
        I::Error: Into<Error>,
        M::Error: Into<Error>,
        B: Serialize + DynamicType,
    {
        block_on(self.0.call_method(destination, path, interface, method, body))
    }

    pub fn emit_signal<'d, 'p, 'i, 'm, D, P, I, M, B>(
        &self, destination: Option<D>, path: P, interface: I, signal: M, body: &B,
    ) -> Result<()>
    where
        D: TryInto<BusName<'d>>,
        P: TryInto<ObjectPath<'p>>,
        I: TryInto<InterfaceName<'i>>,
        M: TryInto<MemberName<'m>>,
        D::Error: Into<Error>,
        P::Error: Into<Error>,
        I::Error: Into<Error>,
        M::Error: Into<Error>,
        B: Serialize + DynamicType,
    {
        block_on(self.0.emit_signal(destination, path, interface, signal, body))
    }

    pub fn request_name<'w, W>(&self, name: W) -> Result<()>
    where
        W: TryInto<WellKnownName<'w>>,
        W::Error: Into<Error>,
    {
        block_on(self.0.request_name(name))
    }

    pub fn request_name_with_flags<'w, W>(&self, name: W, flags: RequestNameFlags) -> Result<RequestNameReply>
    where
        W: TryInto<WellKnownName<'w>>,
        W::Error: Into<Error>,
    {
        block_on(self.0.request_name_with_flags(name, flags))
    }

    pub fn release_name<'w, W>(&self, name: W) -> Result<bool>
    where
        W: TryInto<WellKnownName<'w>>,
        W::Error: Into<Error>,
    {
        block_on(self.0.release_name(name))
    }

    pub fn close(self) -> Result<()> {
        block_on(self.0.close())
    }
}

#[derive(Debug, Clone)]
pub struct ObjectServer(zbus::ObjectServer);

impl ObjectServer {
    #[must_use]
    pub const fn inner(&self) -> &zbus::ObjectServer {
        &self.0
    }

    /// Whether the object was added; `false` when the path already serves this interface.
    pub fn at<'p, P, I>(&self, path: P, interface: I) -> Result<bool>
    where
        I: Interface,
        P: TryInto<ObjectPath<'p>>,
        P::Error: Into<Error>,
    {
        block_on(self.0.at(path, interface)).map(|refused| refused.is_none())
    }

    pub fn remove<'p, I, P>(&self, path: P) -> Result<bool>
    where
        I: Interface,
        P: TryInto<ObjectPath<'p>>,
        P::Error: Into<Error>,
    {
        block_on(self.0.remove::<I, P>(path))
    }

    pub fn interface<'p, P, I>(&self, path: P) -> Result<InterfaceRef<I>>
    where
        I: Interface,
        P: TryInto<ObjectPath<'p>>,
        P::Error: Into<Error>,
    {
        block_on(self.0.interface(path))
    }
}
