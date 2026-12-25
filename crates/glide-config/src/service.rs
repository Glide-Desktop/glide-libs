use std::collections::HashMap;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zbus::fdo::Error::{AccessDenied, InvalidArgs};

pub use glide_ipc::config::{BUS_INTERFACE as INTERFACE, BUS_NAME, BUS_PATH as PATH, Values, flatten, nest};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Change {
    pub id: i64,
    pub key: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub at: i64,
    pub origin: String,
}

pub fn read<T: DeserializeOwned>(values: &Values) -> serde_json::Result<T> {
    serde_json::from_value(nest(values))
}

fn decode(values: HashMap<String, String>) -> Values {
    values.into_iter().filter_map(|(key, text)| Some((key, serde_json::from_str(&text).ok()?))).collect()
}

fn encode(values: &Values) -> HashMap<String, String> {
    values.iter().map(|(key, value)| (key.clone(), value.to_string())).collect()
}

/// A hung daemon must not freeze every app that asks for its settings.
const METHOD_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Client {
    connection: glide_bus::Connection,
}

impl Client {
    pub fn session() -> zbus::Result<Self> {
        let builder = glide_bus::connection::Builder::session()?;
        Ok(Self { connection: builder.method_timeout(METHOD_TIMEOUT).build()? })
    }

    #[must_use]
    pub const fn on(connection: glide_bus::Connection) -> Self {
        Self { connection }
    }

    fn call<B, R>(&self, method: &str, body: &B) -> zbus::Result<R>
    where
        B: Serialize + zbus::DynamicType,
        R: DeserializeOwned + zbus::Type,
    {
        self.connection.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), method, body)?.body().deserialize::<R>()
    }

    pub fn get_all(&self, namespace: &str) -> zbus::Result<Values> {
        self.call::<_, HashMap<String, String>>("GetAll", &(namespace,)).map(decode)
    }

    pub fn set_many(&self, namespace: &str, values: &Values) -> zbus::Result<()> {
        self.call("SetMany", &(namespace, encode(values)))
    }

    pub fn reset(&self, namespace: &str, keys: &[String]) -> zbus::Result<()> {
        self.call("Reset", &(namespace, keys))
    }

    pub fn history(&self, namespace: &str, limit: u32) -> zbus::Result<Vec<Change>> {
        let text: String = self.call("History", &(namespace, limit))?;
        serde_json::from_str(&text).map_err(|err| zbus::Error::Failure(err.to_string()))
    }

    pub fn undo(&self, id: i64) -> zbus::Result<()> {
        self.call("Undo", &(id,))
    }
}

fn values_of<T: Serialize>(value: &T) -> Values {
    serde_json::to_value(value).map(flatten).unwrap_or_default()
}

#[must_use]
pub fn changed_keys<T: Serialize>(before: &T, after: &T) -> Values {
    let before = values_of(before);
    values_of(after).into_iter().filter(|(key, value)| before.get(key) != Some(value)).collect()
}

#[must_use]
pub fn load<T: DeserializeOwned + Default>(namespace: &str) -> T {
    Client::session()
        .and_then(|client| client.get_all(namespace))
        .map(|values| read(&values).unwrap_or_default())
        .unwrap_or_default()
}

/// Unreadable stored values are an error here: saving over them would lose what the user had.
fn edited<T>(stored: &Values, change: impl FnOnce(&mut T)) -> zbus::Result<(T, Values)>
where
    T: Serialize + DeserializeOwned + Clone,
{
    let before: T = read(stored).map_err(|err| zbus::Error::Failure(format!("unreadable settings: {err}")))?;
    let mut after = before.clone();
    change(&mut after);
    let changed = changed_keys(&before, &after);
    Ok((after, changed))
}

pub fn update<T>(namespace: &str, change: impl FnOnce(&mut T)) -> zbus::Result<T>
where
    T: Serialize + DeserializeOwned + Default + Clone,
{
    let client = Client::session()?;
    let (after, changed) = edited(&client.get_all(namespace)?, change)?;
    if !changed.is_empty() {
        client.set_many(namespace, &changed)?;
    }
    Ok(after)
}

#[must_use]
pub fn known_values(known: &Values, text: &str) -> Values {
    let table = text.parse::<toml::Table>().unwrap_or_default();
    let values = serde_json::to_value(table).map(flatten).unwrap_or_default();
    values.into_iter().filter(|(key, _)| known.contains_key(key)).collect()
}

pub fn import_legacy(namespace: &str, path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    // Left in place when unreadable, so a fixed file is still imported on a later start.
    if text.parse::<toml::Table>().is_err() {
        return;
    }
    let Ok(client) = Client::session() else { return };
    let Ok(known) = client.get_all(namespace) else { return };
    for (key, value) in known_values(&known, &text) {
        match client.set_many(namespace, &Values::from([(key, value)])) {
            // A value the daemon refuses will never fit, so it must not hold the rest back.
            Ok(()) => {}
            Err(zbus::Error::FDO(err)) if matches!(*err, InvalidArgs(_) | AccessDenied(_)) => {}
            Err(_) => return,
        }
    }
    let mut moved = path.as_os_str().to_os_string();
    moved.push(".migrated");
    let _ = std::fs::rename(path, moved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default, rename_all = "kebab-case")]
    struct Prefs {
        clear_after: u32,
        offer: bool,
    }

    #[test]
    fn only_the_keys_a_change_touched_are_written() {
        let before = Prefs { clear_after: 30, offer: true };
        let after = Prefs { offer: false, ..before };
        assert_eq!(changed_keys(&before, &after), Values::from([("offer".to_owned(), Value::Bool(false))]));
        assert!(changed_keys(&before, &before).is_empty());
    }

    #[test]
    fn a_change_over_unreadable_values_is_refused() {
        let stored = Values::from([("clear-after".to_owned(), Value::from("soon")), ("offer".to_owned(), true.into())]);
        assert!(edited(&stored, |prefs: &mut Prefs| prefs.offer = false).is_err());
        let stored = Values::from([("offer".to_owned(), true.into())]);
        let (_, changed) = edited(&stored, |prefs: &mut Prefs| prefs.offer = false).expect("readable");
        assert_eq!(changed, Values::from([("offer".to_owned(), Value::Bool(false))]));
    }

    #[test]
    fn a_legacy_file_brings_only_the_keys_the_namespace_knows() {
        let known =
            Values::from([("font-size".to_owned(), Value::from(13.0)), ("cursor".to_owned(), Value::from("block"))]);
        let values = known_values(&known, "font-size = 17.0\nfuture-option = true\n# comment\n");
        assert_eq!(values, Values::from([("font-size".to_owned(), Value::from(17.0))]));
        assert!(known_values(&known, "font-size = [").is_empty(), "an unreadable file brings nothing");
    }
}
