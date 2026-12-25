use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use glide_bus::connection::Builder;
use glide_bus::fdo::DBusProxy;
use glide_bus::{Connection, MessageIterator, Proxy, error_reply};

struct Bus(Child, String);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn bus() -> Option<Bus> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .inspect_err(|err| eprintln!("no dbus-daemon ({err}); skipping"))
        .ok()?;
    let mut address = String::new();
    BufReader::new(child.stdout.take()?).read_line(&mut address).ok()?;
    Some(Bus(child, address.trim().to_owned()))
}

struct Echo(Connection);

#[allow(clippy::unused_self)] // D-Bus members are methods
#[zbus::interface(name = "org.example.Echo")]
impl Echo {
    fn say(&self, text: &str) -> String {
        // A handler may signal through the blocking connection it is served on.
        self.0.emit_signal(None::<&str>, "/echo", "org.example.Echo", "Said", &(text,)).expect("signal");
        text.to_owned()
    }

    fn refuse(&self) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::AccessDenied("no".into()))
    }

    fn sleep(&self) {
        std::thread::sleep(Duration::from_secs(2));
    }

    #[zbus(property)]
    fn mood(&self) -> &'static str {
        "calm"
    }
}

fn serve(bus: &Bus) -> Connection {
    let server = Builder::address(bus.1.as_str()).and_then(Builder::build).expect("server");
    assert!(server.object_server().at("/echo", Echo(server.clone())).expect("served"));
    server.request_name("org.example.Echo").expect("name");
    server
}

#[test]
fn an_idle_connection_keeps_serving_and_signals_from_inside_a_handler() {
    let Some(bus) = bus() else { return };
    let _server = serve(&bus);
    let client = Builder::address(bus.1.as_str()).and_then(Builder::build).expect("client");
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.example.Echo")
        .build()
        .expect("rule");
    let mut signals = MessageIterator::for_match_rule(rule, &client, None).expect("rule added");
    let echo = Proxy::new(&client, "org.example.Echo", "/echo", "org.example.Echo").expect("proxy");
    assert_eq!(echo.call::<_, _, String>("Say", &("hi",)).expect("answer"), "hi");
    let said = signals.next().expect("open").expect("signal");
    assert_eq!(said.body().deserialize::<String>().expect("text"), "hi");
    assert_eq!(echo.get_property::<String>("Mood").expect("property"), "calm");
    assert!(
        DBusProxy::new(&client).expect("bus").name_has_owner("org.example.Echo".try_into().expect("name")).unwrap()
    );
}

#[test]
fn a_refusal_keeps_its_name_and_a_hung_peer_times_out_without_one() {
    let Some(bus) = bus() else { return };
    let _server = serve(&bus);
    let client = Builder::address(bus.1.as_str())
        .and_then(|builder| builder.method_timeout(Duration::from_millis(300)).build())
        .expect("client");
    let echo = Proxy::new(&client, "org.example.Echo", "/echo", "org.example.Echo").expect("proxy");
    let refused = echo.call::<_, _, ()>("Refuse", &()).expect_err("refused");
    assert_eq!(error_reply(&refused), Some(("org.freedesktop.DBus.Error.AccessDenied".to_owned(), Some("no"))));
    let hung = echo.call::<_, _, ()>("Sleep", &()).expect_err("too slow");
    assert_eq!(error_reply(&hung), None, "{hung}");
}

#[test]
fn a_handler_that_blocks_holds_up_only_its_own_connection() {
    let Some(bus) = bus() else { return };
    let _server = serve(&bus);
    let connect = || Builder::address(bus.1.as_str()).and_then(Builder::build).expect("client");
    let (stuck, free) = (connect(), connect());
    let hung = std::thread::spawn(move || {
        Proxy::new(&stuck, "org.example.Echo", "/echo", "org.example.Echo")
            .and_then(|echo| echo.call::<_, _, ()>("Sleep", &()))
    });
    std::thread::sleep(Duration::from_millis(300));
    let started = std::time::Instant::now();
    DBusProxy::new(&free).expect("bus").list_names().expect("answer");
    assert!(started.elapsed() < Duration::from_secs(1), "took {:?}", started.elapsed());
    hung.join().expect("no panic").expect("answered in the end");
}
