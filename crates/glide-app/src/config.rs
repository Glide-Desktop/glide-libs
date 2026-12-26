use std::collections::HashMap;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};

pub use glide_config::service::{Change, Client, changed_keys, load, read, update};
pub use glide_ipc::config::{
    BUS_INTERFACE as INTERFACE, BUS_NAME, BUS_PATH as PATH, CHANGED, SHELL, Values, flatten, nest,
};

pub type Sink = Box<dyn Fn(Values) -> bool + Send>;

fn changes_of(
    connection: &glide_bus::Connection, watches: &[(String, Sink)],
) -> zbus::Result<glide_bus::MessageIterator> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)
        .interface(INTERFACE)
        .member(CHANGED);
    let rule = match watches {
        [(only, _)] => rule.arg(0, only.clone()),
        _ => rule,
    };
    glide_bus::MessageIterator::for_match_rule(rule.build()?, connection, None)
}

fn follow(connection: glide_bus::Connection, watches: &mut Vec<(String, Sink)>) -> zbus::Result<()> {
    let changes = changes_of(&connection, watches)?;
    let client = Client::on(connection);
    let loaded: Vec<_> = watches.iter().map(|(namespace, _)| client.get_all(namespace)).collect();
    let answered = loaded.iter().any(Result::is_ok);
    let mut failure = None;
    for ((namespace, sink), values) in std::mem::take(watches).into_iter().zip(loaded) {
        match values {
            Ok(values) => {
                if sink(values) {
                    watches.push((namespace, sink));
                }
            }
            Err(_) if answered => watch_many(vec![(namespace, sink)]),
            Err(err) => {
                watches.push((namespace, sink));
                failure = Some(err);
            }
        }
    }
    if let Some(err) = failure {
        return Err(err);
    }
    if watches.is_empty() {
        return Ok(());
    }
    for message in changes {
        let message = message?;
        let Ok((named, _)) = message.body().deserialize::<(String, HashMap<String, String>)>() else { continue };
        let mut failure = None;
        watches.retain(|(namespace, sink)| {
            *namespace != named
                || match client.get_all(namespace) {
                    Ok(values) => sink(values),
                    Err(err) => {
                        failure = Some(err);
                        true
                    }
                }
        });
        if let Some(err) = failure {
            return Err(err);
        }
        if watches.is_empty() {
            return Ok(());
        }
    }
    Err(zbus::Error::Failure("the session bus connection closed".into()))
}

pub fn watch_with(namespace: &str, sink: impl Fn(Values) -> bool + Send + 'static) {
    watch_many(vec![(namespace.to_owned(), Box::new(sink))]);
}

pub fn watch_many(mut watches: Vec<(String, Sink)>) {
    let Some((first, _)) = watches.first() else { return };
    let spawned = std::thread::Builder::new().name(format!("glide-config-{first}")).spawn(move || {
        let mut backoff = crate::RETRY;
        loop {
            let started = std::time::Instant::now();
            match glide_bus::Connection::session().and_then(|connection| follow(connection, &mut watches)) {
                Ok(()) => return,
                Err(err) => {
                    let namespaces: Vec<&str> = watches.iter().map(|(namespace, _)| namespace.as_str()).collect();
                    tracing::debug!("stopped following the {} settings: {err}", namespaces.join(", "));
                }
            }
            if started.elapsed() > crate::MAX_RETRY {
                backoff = crate::RETRY;
            }
            std::thread::sleep(backoff);
            backoff = (backoff * 2).min(crate::MAX_RETRY);
        }
    });
    if let Err(err) = spawned {
        tracing::warn!("cannot follow the settings: {err}");
    }
}

#[must_use]
pub fn watch(namespace: &str) -> UnboundedReceiver<Values> {
    let (sender, receiver) = unbounded();
    watch_with(namespace, move |values| sender.unbounded_send(values).is_ok());
    receiver
}
