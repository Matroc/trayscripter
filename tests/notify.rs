//! `notify` against a notification service of our own: what the call carries,
//! and that the default action opens its `href`.
//!
//! The activation path is the part that fails silently: the notifier reports it
//! as a signal after the call, on the same connection, so the listener has to
//! exist before `Notify`. A fake service on a private bus covers the exchange;
//! `xdg-open` is a script in a temporary directory, so the opened URL is
//! observable without a browser.
//!
//! One fake serves the whole binary, so the tests take turns behind a lock.

#![cfg(all(target_os = "linux", feature = "webview"))]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use trayscripter::notify;
use trayscripter::url::Notification;
use zbus::zvariant::OwnedValue;

/// A session bus of our own, so the test does not depend on the machine's.
static BUS_ADDRESS: LazyLock<String> = LazyLock::new(|| {
    let output = std::process::Command::new("dbus-daemon")
        .args(["--session", "--fork", "--print-address=1", "--print-pid=1"])
        .output()
        .expect("dbus-daemon must run for this test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let address = stdout
        .lines()
        .next()
        .expect("dbus-daemon prints an address")
        .trim()
        .to_string();
    // Safety: written before any test thread calls into the notifier and never
    // changed afterwards.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };
    address
});

/// The runtime the fake service is served from, kept alive for the binary.
static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("trayscripter-notify-test")
        .enable_all()
        .build()
        .expect("a runtime for the fake notifier")
});

/// The bus name can be claimed once, so the tests take turns.
static TURNS: Mutex<()> = Mutex::new(());

/// Whether the fake reports a click on the notification it was shown.
static ACTIVATE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Default)]
struct Received {
    summary: String,
    body: String,
    actions: Vec<String>,
    silent: bool,
}

static RECEIVED: Mutex<Option<Received>> = Mutex::new(None);

struct FakeNotifier;

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl FakeNotifier {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        _app_name: String,
        _replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        _expire_timeout: i32,
    ) -> zbus::fdo::Result<u32> {
        let silent = hints
            .get("suppress-sound")
            .and_then(|value| value.try_clone().ok())
            .and_then(|value| bool::try_from(value).ok())
            .unwrap_or(false);
        *RECEIVED.lock().expect("the received slot") = Some(Received {
            summary,
            body,
            actions,
            silent,
        });
        let id = 1u32;
        if ACTIVATE.load(Ordering::SeqCst) {
            // After the answer, so the signal cannot arrive before the caller
            // knows which id it is about.
            let connection = connection.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let _ = connection
                    .emit_signal(
                        None::<&str>,
                        "/org/freedesktop/Notifications",
                        "org.freedesktop.Notifications",
                        "ActionInvoked",
                        &(id, "default"),
                    )
                    .await;
            });
        }
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    async fn get_capabilities(&self) -> zbus::fdo::Result<Vec<String>> {
        Ok(vec!["actions".to_string(), "body".to_string()])
    }
}

/// The directory holding the fake `xdg-open`, and the file it appends to.
struct Opener {
    dir: PathBuf,
}

static OPENER: LazyLock<Opener> = LazyLock::new(|| {
    let dir = std::env::temp_dir().join(format!("trayscripter-notify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory for the fake opener");
    let script = dir.join("xdg-open");
    let opened = dir.join("opened");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display()),
    )
    .expect("the fake opener");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut paths = vec![dir.clone()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let joined = std::env::join_paths(paths).expect("a path list");
    // Safety: set once, before the first `notify::send` of this binary, and the
    // fake only ever adds a directory in front.
    unsafe { std::env::set_var("PATH", joined) };
    Opener { dir }
});

fn serve() {
    let _ = &*BUS_ADDRESS;
    RUNTIME.block_on(async {
        let connection = zbus::Connection::session()
            .await
            .expect("the fake notifier connects to the private bus");
        connection
            .request_name("org.freedesktop.Notifications")
            .await
            .expect("the name is free");
        connection
            .object_server()
            .at("/org/freedesktop/Notifications", FakeNotifier)
            .await
            .expect("the object is served");
        // The connection must outlive the setup.
        std::mem::forget(connection);
    });
}

static SERVED: LazyLock<()> = LazyLock::new(|| {
    serve();
});

#[test]
fn a_notification_carries_its_text_and_a_default_action() {
    let _turn = TURNS.lock().expect("the notifier is not poisoned");
    let _served = &*SERVED;
    let _opener = &*OPENER;
    ACTIVATE.store(true, Ordering::SeqCst);
    *RECEIVED.lock().unwrap() = None;

    let notification = Notification {
        title: "Title".to_string(),
        subtitle: "Sub".to_string(),
        body: "Body".to_string(),
        href: Some("https://example.com/x".to_string()),
        silent: true,
    };
    notify::send(&notification).expect("the notifier accepts the notification");

    let received = RECEIVED
        .lock()
        .unwrap()
        .clone()
        .expect("the fake notifier was called");
    assert_eq!(received.summary, "Title");
    assert_eq!(received.body, "Sub\nBody");
    assert_eq!(received.actions, vec!["default".to_string()]);
    assert!(received.silent, "silent becomes suppress-sound");

    // The click opens the href through the opener, which is a script here. The
    // script's redirection creates the file before it appends the URL, so wait
    // for the URL itself rather than for the file.
    let opened = OPENER.dir.join("opened");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut text = String::new();
    while Instant::now() < deadline {
        text = std::fs::read_to_string(&opened).unwrap_or_default();
        if text.contains("https://example.com/x") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        text.contains("https://example.com/x"),
        "the opener did not record the url: {text:?}"
    );
}

#[test]
fn a_plain_notification_has_no_action_and_waits_for_nothing() {
    let _turn = TURNS.lock().expect("the notifier is not poisoned");
    let _served = &*SERVED;
    let _opener = &*OPENER;
    ACTIVATE.store(false, Ordering::SeqCst);
    *RECEIVED.lock().unwrap() = None;

    let notification = Notification {
        title: "T".to_string(),
        subtitle: String::new(),
        body: "B".to_string(),
        href: None,
        silent: false,
    };
    let started = Instant::now();
    notify::send(&notification).expect("the notifier accepts the notification");
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "without an href there is no signal to wait for"
    );
    let received = RECEIVED
        .lock()
        .unwrap()
        .clone()
        .expect("the fake notifier was called");
    assert_eq!(received.body, "B");
    assert!(received.actions.is_empty());
    assert!(!received.silent);
}
