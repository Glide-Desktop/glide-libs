use std::collections::HashMap;
use std::io::BufRead;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glide_app::config::{self, Sink, Values};
use zbus::object_server::SignalEmitter;

type Store = Arc<Mutex<HashMap<String, HashMap<String, String>>>>;

struct Service(Store);

#[zbus::interface(name = "org.glide.Config1")]
impl Service {
    fn get_all(&self, namespace: &str) -> zbus::fdo::Result<HashMap<String, String>> {
        self.0
            .lock()
            .expect("lock")
            .get(namespace)
            .cloned()
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(namespace.to_owned()))
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, namespace: &str, values: HashMap<String, String>)
    -> zbus::Result<()>;
}

fn sink(name: &'static str, sender: &Sender<(&'static str, Values)>, answers: usize) -> (String, Sink) {
    let (sender, left) = (sender.clone(), std::cell::Cell::new(answers));
    let sink = move |values| {
        left.set(left.get() - 1);
        sender.send((name, values)).is_ok() && left.get() > 0
    };
    (name.to_owned(), Box::new(sink))
}

fn next(receiver: &Receiver<(&'static str, Values)>) -> Option<(&'static str, String)> {
    let (name, values) = receiver.recv_timeout(Duration::from_secs(5)).ok()?;
    Some((name, values.get("size").map(ToString::to_string).unwrap_or_default()))
}

#[test]
fn several_namespaces_are_followed_on_one_connection_and_a_refused_one_does_not_hold_the_rest() {
    let Ok(mut daemon) = std::process::Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        eprintln!("no dbus-daemon; skipping");
        return;
    };
    let mut address = String::new();
    if let Some(out) = daemon.stdout.take() {
        let _ = std::io::BufReader::new(out).read_line(&mut address);
    }
    // SAFETY: this test binary runs this single test, and no other thread exists before this point.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address.trim()) };

    let values = |size: i32| HashMap::from([("size".to_owned(), size.to_string())]);
    let store: Store = Arc::new(Mutex::new(HashMap::from([("a".into(), values(1)), ("b".into(), values(2))])));
    let service = glide_bus::connection::Builder::session()
        .and_then(|builder| builder.serve_at(config::PATH, Service(Arc::clone(&store))))
        .and_then(|builder| builder.name(config::BUS_NAME))
        .and_then(glide_bus::connection::Builder::build)
        .expect("the settings service");
    let set = |namespace: &str, size: i32| {
        store.lock().expect("lock").insert(namespace.to_owned(), values(size));
        service
            .emit_signal(None::<&str>, config::PATH, config::INTERFACE, config::CHANGED, &(namespace, values(size)))
            .expect("signal");
    };

    let (sender, receiver) = channel();
    config::watch_many(vec![sink("a", &sender, 9), sink("missing", &sender, 9), sink("b", &sender, 2)]);
    assert_eq!(next(&receiver), Some(("a", "1".into())));
    assert_eq!(next(&receiver), Some(("b", "2".into())));
    set("a", 3);
    assert_eq!(next(&receiver), Some(("a", "3".into())), "only the changed namespace is read again");
    set("b", 4);
    assert_eq!(next(&receiver), Some(("b", "4".into())));
    set("b", 5);
    set("a", 6);
    assert_eq!(next(&receiver), Some(("a", "6".into())), "a sink that is done hears nothing more");
    store.lock().expect("lock").insert("missing".into(), values(7));
    assert_eq!(next(&receiver), Some(("missing", "7".into())), "the refused namespace keeps being asked for");

    let _ = daemon.kill();
    let _ = daemon.wait();
}
