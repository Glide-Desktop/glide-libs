use std::collections::HashMap;

use zbus::fdo::{ConnectionCredentials, ManagedObjects, NameOwnerChangedStream, PropertiesChangedStream, Result};
use zbus::names::{BusName, InterfaceName, OwnedBusName, OwnedUniqueName, WellKnownName};
use zbus::{MatchRule, OwnedVariant, Variant};

use crate::iter::Blocking;
use crate::proxy::{Builder, Wraps};
use crate::{Connection, block_on};

macro_rules! proxies {
    ($($name:ident),*) => {$(
        #[derive(Debug, Clone)]
        pub struct $name<'a>(zbus::fdo::$name<'a>);

        impl<'a> From<zbus::fdo::$name<'a>> for $name<'a> {
            fn from(proxy: zbus::fdo::$name<'a>) -> Self {
                Self(proxy)
            }
        }

        impl<'a> Wraps<'a> for $name<'a> {
            type Inner = zbus::fdo::$name<'a>;
        }

        impl<'a> $name<'a> {
            pub fn builder(connection: &Connection) -> Builder<'a, Self> {
                Builder::new(connection)
            }
        }
    )*};
}

proxies!(DBusProxy, PropertiesProxy, ObjectManagerProxy);

impl DBusProxy<'_> {
    pub fn new(connection: &Connection) -> zbus::Result<Self> {
        Self::builder(connection).build()
    }

    pub fn add_match_rule(&self, rule: MatchRule<'_>) -> Result<()> {
        block_on(self.0.add_match_rule(rule))
    }

    pub fn list_names(&self) -> Result<Vec<OwnedBusName>> {
        block_on(self.0.list_names())
    }

    pub fn list_queued_owners(&self, name: WellKnownName<'_>) -> Result<Vec<OwnedUniqueName>> {
        block_on(self.0.list_queued_owners(name))
    }

    pub fn name_has_owner(&self, name: BusName<'_>) -> Result<bool> {
        block_on(self.0.name_has_owner(name))
    }

    pub fn get_name_owner(&self, name: BusName<'_>) -> Result<OwnedUniqueName> {
        block_on(self.0.get_name_owner(name))
    }

    pub fn get_connection_unix_process_id(&self, name: BusName<'_>) -> Result<u32> {
        block_on(self.0.get_connection_unix_process_id(name))
    }

    pub fn get_connection_credentials(&self, name: BusName<'_>) -> Result<ConnectionCredentials> {
        block_on(self.0.get_connection_credentials(name))
    }

    pub fn receive_name_owner_changed(&self) -> zbus::Result<Blocking<NameOwnerChangedStream>> {
        block_on(self.0.receive_name_owner_changed()).map(Blocking::new)
    }

    pub fn receive_name_owner_changed_with_args(
        &self, args: &[(u8, &str)],
    ) -> zbus::Result<Blocking<NameOwnerChangedStream>> {
        block_on(self.0.receive_name_owner_changed_with_args(args)).map(Blocking::new)
    }
}

impl PropertiesProxy<'_> {
    pub fn get(&self, interface: InterfaceName<'_>, property: &str) -> Result<OwnedVariant> {
        block_on(self.0.get(interface, property))
    }

    pub fn get_all(&self, interface: InterfaceName<'_>) -> Result<HashMap<String, OwnedVariant>> {
        block_on(self.0.get_all(interface))
    }

    pub fn set(&self, interface: InterfaceName<'_>, property: &str, value: &Variant<'_>) -> Result<()> {
        block_on(self.0.set(interface, property, value))
    }

    pub fn receive_properties_changed(&self) -> zbus::Result<Blocking<PropertiesChangedStream>> {
        block_on(self.0.receive_properties_changed()).map(Blocking::new)
    }
}

impl ObjectManagerProxy<'_> {
    pub fn get_managed_objects(&self) -> Result<ManagedObjects> {
        block_on(self.0.get_managed_objects())
    }
}
