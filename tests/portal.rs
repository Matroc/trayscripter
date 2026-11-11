//! The screenshot portal round trip, against a portal of our own.
//!
//! The grab cannot be exercised against a compositor here, but the part that
//! goes wrong silently is the D-Bus exchange: the request path derived from the
//! token, the answer arriving as a signal on that path, the `uri` in the
//! results, the file behind it. A fake portal on a private session bus covers
//! exactly that, including the refusal a compositor can send instead.
//!
//! One fake serves the whole binary — a bus name can be claimed once — so the
//! two tests share it behind a lock and say what it should answer with.

#![cfg(all(target_os = "linux", feature = "webview"))]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

use trayscripter::portal;
use zbus::zvariant::{ObjectPath, OwnedValue};

/// A session bus of our own: a real `dbus-daemon`, so the test does not depend
/// on whatever bus the machine running the suite happens to have.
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
    // The daemon outlives this test on purpose.
    // Safety: the value is written before any test spawns a worker thread and
    // never changes afterwards.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };
    address
});

/// The tokio runtime the fake portal is served from, kept alive for the whole
/// binary: `zbus` is built with that backend here, so its tasks need one.
static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("trayscripter-portal-test")
        .enable_all()
        .build()
        .expect("a runtime for the fake portal")
});

/// What the fake portal answers with: `0` is a picture, `2` is a refusal.
static ANSWER: AtomicU32 = AtomicU32::new(0);

/// The picture the fake hands out, written once for the binary.
static PICTURE: LazyLock<PathBuf> = LazyLock::new(|| {
    let dir = std::env::temp_dir().join(format!("trayscripter-portal-{}", std::process::id()));
    let path = dir.join("shot.png");
    std::fs::create_dir_all(&dir).expect("a directory");
    let image = image::RgbaImage::from_pixel(320, 200, image::Rgba([12, 200, 40, 255]));
    image.save(&path).expect("the fake portal writes a picture");
    path
});

/// The served portal, and the lock that keeps the two tests from interleaving
/// their answers.
static PORTAL: LazyLock<Mutex<PathBuf>> = LazyLock::new(|| Mutex::new(serve()));

struct FakePortal;

#[zbus::interface(name = "org.freedesktop.portal.Screenshot")]
impl FakePortal {
    async fn screenshot(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        _parent_window: &str,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<ObjectPath<'static>> {
        let sender = header
            .sender()
            .ok_or_else(|| zbus::fdo::Error::Failed("no sender".to_string()))?
            .to_string();
        let token: String = options
            .get("handle_token")
            .and_then(|value| value.try_clone().ok())
            .and_then(|value| String::try_from(value).ok())
            .ok_or_else(|| zbus::fdo::Error::Failed("no handle_token".to_string()))?;
        let code = ANSWER.load(Ordering::SeqCst);
        // The answer goes out on the path the caller derived from our token: it
        // registered its match before calling, so it is already listening.
        let path = portal::request_path(&sender, &token);
        let mut results: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
        if code == 0 {
            results.insert(
                "uri",
                zbus::zvariant::Value::from(format!("file://{}", PICTURE.display())),
            );
        }
        connection
            .emit_signal(
                None::<&str>,
                path.clone(),
                "org.freedesktop.portal.Request",
                "Response",
                &(code, results),
            )
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        ObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

/// Serve a fake portal on the private bus, and return what the lock guards.
fn serve() -> PathBuf {
    let _ = &*BUS_ADDRESS;
    RUNTIME.block_on(async {
        let connection = zbus::Connection::session()
            .await
            .expect("the fake portal connects to the private bus");
        connection
            .request_name("org.freedesktop.portal.Desktop")
            .await
            .expect("the name is free");
        connection
            .object_server()
            .at("/org/freedesktop/portal/desktop", FakePortal)
            .await
            .expect("the portal object is served");
        // The same bus name carries every portal interface, so the shortcuts
        // one has to be served by the connection that owns it.
        connection
            .object_server()
            .at("/org/freedesktop/portal/desktop", FakeShortcuts)
            .await
            .expect("the shortcuts interface is served");
        // The connection has to outlive the setup: hand it to the runtime so it
        // is not dropped when this future finishes.
        std::mem::forget(connection);
    });
    PICTURE.clone()
}

#[test]
fn a_grab_comes_back_as_pixels() {
    let _portal = PORTAL.lock().expect("the fake portal is not poisoned");
    ANSWER.store(0, Ordering::SeqCst);
    // The grab deletes the file it read, so each pass writes a fresh one.
    std::fs::create_dir_all(PICTURE.parent().expect("a parent")).expect("a directory");
    image::RgbaImage::from_pixel(320, 200, image::Rgba([12, 200, 40, 255]))
        .save(&*PICTURE)
        .expect("a picture to hand out");

    let screen = portal::grab((0.0, 0.0, 320.0, 200.0)).expect("the portal answers");
    assert_eq!(screen.image.width(), 320);
    assert_eq!(screen.image.height(), 200);
    assert_eq!(
        *screen.image.get_pixel(10, 10),
        image::Rgba([12, 200, 40, 255])
    );
    // The picture was the portal's temporary file, so it is cleaned up.
    assert!(!PICTURE.exists(), "the grabbed file must be removed");

    // A monitor is cut out of the grab, downscaled, and travels as a data URI.
    let uri = portal::monitor_uri(&screen, (0.0, 0.0, 320.0, 200.0), 160).expect("a picture");
    assert!(uri.starts_with("data:image/png;base64,"));
}

#[test]
fn a_refusal_is_reported_as_one() {
    let _portal = PORTAL.lock().expect("the fake portal is not poisoned");
    ANSWER.store(2, Ordering::SeqCst);
    let Err(error) = portal::grab((0.0, 0.0, 320.0, 200.0)) else {
        panic!("the portal refused the request, so a grab must fail");
    };
    assert!(
        error.contains("refused"),
        "the refusal must say so, got {error:?}"
    );
}

/// A stand-in for the global shortcuts portal: it answers the two requests and
/// then activates the first shortcut it was asked for, which is the part our
/// side has to read.
struct FakeShortcuts;

#[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl FakeShortcuts {
    async fn create_session(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<ObjectPath<'static>> {
        let token = token_of(&options)?;
        let sender = sender_of(&header)?;
        let path = portal::request_path(&sender, &token);
        let mut results: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
        results.insert(
            "session_handle",
            zbus::zvariant::Value::from("/org/freedesktop/portal/desktop/session/test/s"),
        );
        connection
            .emit_signal(
                None::<&str>,
                path.clone(),
                "org.freedesktop.portal.Request",
                "Response",
                &(0u32, results),
            )
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        ObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    async fn bind_shortcuts(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        _session: ObjectPath<'_>,
        shortcuts: Vec<(String, HashMap<String, OwnedValue>)>,
        _parent: &str,
        options: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<ObjectPath<'static>> {
        let token = token_of(&options)?;
        let sender = sender_of(&header)?;
        let path = portal::request_path(&sender, &token);
        let first = shortcuts.first().map(|(chord, _)| chord.clone());
        // The user accepts everything the application asked for.
        let bound = shortcuts;
        let mut results: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
        results.insert("shortcuts", zbus::zvariant::Value::from(bound));
        connection
            .emit_signal(
                None::<&str>,
                path.clone(),
                "org.freedesktop.portal.Request",
                "Response",
                &(0u32, results),
            )
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        // A press, once the binding is in place.
        if let Some(chord) = first {
            let connection = connection.clone();
            RUNTIME.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                let mut options: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
                options.insert("activation_token", zbus::zvariant::Value::from(""));
                let _ = connection
                    .emit_signal(
                        None::<&str>,
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.GlobalShortcuts",
                        "Activated",
                        &(
                            zbus::zvariant::ObjectPath::try_from(
                                "/org/freedesktop/portal/desktop/session/test/s",
                            )
                            .expect("a session path"),
                            chord,
                            0u64,
                            options,
                        ),
                    )
                    .await;
            });
        }
        ObjectPath::try_from(path).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

fn sender_of(header: &zbus::message::Header<'_>) -> zbus::fdo::Result<String> {
    Ok(header
        .sender()
        .ok_or_else(|| zbus::fdo::Error::Failed("no sender".to_string()))?
        .to_string())
}

fn token_of(options: &HashMap<String, OwnedValue>) -> zbus::fdo::Result<String> {
    options
        .get("handle_token")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| String::try_from(value).ok())
        .ok_or_else(|| zbus::fdo::Error::Failed("no handle_token".to_string()))
}

/// The portal path: the chords are asked for, and an activation comes back.
#[test]
fn a_portal_activation_reaches_the_application() {
    let _portal = PORTAL.lock().expect("the fake portal is not poisoned");
    // The portal path reports its failures through the log, so the test needs
    // to see it.
    trayscripter::logging::init("debug");
    let (pressed_tx, pressed_rx) = std::sync::mpsc::channel();
    let bindings = portal::shortcuts::Bindings::new(move |chord: &str| {
        let _ = pressed_tx.send(chord.to_string());
    });
    bindings.sync(&[portal::shortcuts::Wanted {
        chord: "ctrl+alt+t".to_string(),
        description: "test: Toggle".to_string(),
    }]);
    let chord = pressed_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the activation arrives");
    assert_eq!(chord, "ctrl+alt+t");
}
