use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::names::{BusName, InterfaceName, MemberName};
use zbus::proxy::{CacheProperties, Defaults, SignalStream};
use zbus::wire::{DynamicDeserialize, DynamicType};
use zbus::{Error, Message, ObjectPath, Result, Type};

use crate::iter::Blocking;
use crate::{Connection, block_on};

pub type SignalIterator<'a> = Blocking<SignalStream<'a>>;

/// A blocking proxy and the async one it drives.
pub trait Wraps<'a>: From<Self::Inner> {
    type Inner: From<zbus::Proxy<'a>> + Defaults;
}

#[must_use]
pub struct Builder<'a, T: Wraps<'a>>(zbus::proxy::Builder<'a, T::Inner>);

// zbus reports a bad name or path from `build`; the setters stay fallible to chain like they did in zbus 5.
#[allow(clippy::unnecessary_wraps)]
impl<'a, T: Wraps<'a>> Builder<'a, T> {
    pub fn new(connection: &Connection) -> Self {
        Self(zbus::proxy::Builder::new(connection.inner()))
    }

    pub fn destination<D>(self, destination: D) -> Result<Self>
    where
        D: TryInto<BusName<'a>>,
        D::Error: Into<Error>,
    {
        Ok(Self(self.0.destination(destination)))
    }

    pub fn path<P>(self, path: P) -> Result<Self>
    where
        P: TryInto<ObjectPath<'a>>,
        P::Error: Into<Error>,
    {
        Ok(Self(self.0.path(path)))
    }

    pub fn interface<I>(self, interface: I) -> Result<Self>
    where
        I: TryInto<InterfaceName<'a>>,
        I::Error: Into<Error>,
    {
        Ok(Self(self.0.interface(interface)))
    }

    pub fn cache_properties(self, cache: CacheProperties) -> Self {
        Self(self.0.cache_properties(cache))
    }

    pub fn build(self) -> Result<T> {
        block_on(self.0.build()).map(T::from)
    }
}

#[derive(Debug, Clone)]
pub struct Proxy<'a>(zbus::Proxy<'a>);

impl<'a> From<zbus::Proxy<'a>> for Proxy<'a> {
    fn from(proxy: zbus::Proxy<'a>) -> Self {
        Self(proxy)
    }
}

impl<'a> Wraps<'a> for Proxy<'a> {
    type Inner = zbus::Proxy<'a>;
}

impl<'a> Proxy<'a> {
    pub fn new<D, P, I>(connection: &Connection, destination: D, path: P, interface: I) -> Result<Self>
    where
        D: TryInto<BusName<'a>>,
        P: TryInto<ObjectPath<'a>>,
        I: TryInto<InterfaceName<'a>>,
        D::Error: Into<Error>,
        P::Error: Into<Error>,
        I::Error: Into<Error>,
    {
        block_on(zbus::Proxy::new(connection.inner(), destination, path, interface)).map(Self)
    }

    pub fn new_owned<D, P, I>(connection: Connection, destination: D, path: P, interface: I) -> Result<Self>
    where
        D: TryInto<BusName<'static>>,
        P: TryInto<ObjectPath<'static>>,
        I: TryInto<InterfaceName<'static>>,
        D::Error: Into<Error>,
        P::Error: Into<Error>,
        I::Error: Into<Error>,
    {
        block_on(zbus::Proxy::new_owned(connection.into_inner(), destination, path, interface)).map(Self)
    }

    #[must_use]
    pub const fn inner(&self) -> &zbus::Proxy<'a> {
        &self.0
    }

    #[must_use]
    pub fn destination(&self) -> &BusName<'a> {
        self.0.destination()
    }

    #[must_use]
    pub fn path(&self) -> &ObjectPath<'a> {
        self.0.path()
    }

    pub fn get_property<T>(&self, property: &str) -> Result<T>
    where
        T: DeserializeOwned + Type,
    {
        block_on(self.0.get_property(property))
    }

    pub fn set_property<T>(&self, property: &str, value: T) -> zbus::fdo::Result<()>
    where
        T: Serialize + Type,
    {
        block_on(self.0.set_property(property, value))
    }

    pub fn call_method<'m, M, B>(&self, method: M, body: &B) -> Result<Message>
    where
        M: TryInto<MemberName<'m>>,
        M::Error: Into<Error>,
        B: Serialize + DynamicType,
    {
        block_on(self.0.call_method(method, body))
    }

    pub fn call<'m, M, B, R>(&self, method: M, body: &B) -> Result<R>
    where
        M: TryInto<MemberName<'m>>,
        M::Error: Into<Error>,
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        block_on(self.0.call(method, body))
    }

    pub fn call_noreply<'m, M, B>(&self, method: M, body: &B) -> Result<()>
    where
        M: TryInto<MemberName<'m>>,
        M::Error: Into<Error>,
        B: Serialize + DynamicType,
    {
        block_on(self.0.call_noreply(method, body))
    }

    pub fn receive_signal<'m, M>(&self, signal: M) -> Result<SignalIterator<'m>>
    where
        M: TryInto<MemberName<'m>>,
        M::Error: Into<Error>,
    {
        block_on(self.0.receive_signal(signal)).map(Blocking::new)
    }
}
