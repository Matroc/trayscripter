//! Desktop notifications, one platform body each.
//!
//! A notification is the only scheme command with no result to show inside the
//! tray, so its failures are reported to the log and never fail the URL.

use crate::url::Notification;

/// Join the two text fields the way each notifier wants one body.
///
/// The macOS notifier takes the two fields separately (the app posts it in
/// process), so no caller there needs this.
#[cfg(any(target_os = "linux", windows))]
fn body_text(notification: &Notification) -> String {
    match (
        notification.subtitle.is_empty(),
        notification.body.is_empty(),
    ) {
        (false, false) => format!("{}\n{}", notification.subtitle, notification.body),
        (false, true) => notification.subtitle.clone(),
        _ => notification.body.clone(),
    }
}

/// Show `notification`. `Ok` once the platform accepted it.
#[cfg(target_os = "linux")]
pub fn send(notification: &Notification) -> Result<(), String> {
    crate::portal::runtime().block_on(exchange(notification))
}

#[cfg(target_os = "linux")]
async fn exchange(notification: &Notification) -> Result<(), String> {
    use std::collections::HashMap;
    use std::time::Duration;
    use zbus::match_rule::MatchRule;
    use zbus::zvariant::Value;

    let connection = zbus::Connection::session()
        .await
        .map_err(|e| format!("cannot show a notification: no session bus: {e}"))?;
    // Registered before `Notify`: a notifier that reports the activation at
    // once would otherwise report it before anyone listens.
    let mut actions = match MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.Notifications")
        .and_then(|rule| rule.member("ActionInvoked"))
        .and_then(|rule| rule.sender("org.freedesktop.Notifications"))
    {
        Ok(rule) => zbus::MessageStream::for_match_rule(rule.build(), &connection, Some(4))
            .await
            .map_err(|e| format!("cannot show a notification: {e}"))?,
        Err(e) => return Err(format!("cannot show a notification: {e}")),
    };
    let proxy = zbus::Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .await
    .map_err(|e| format!("cannot show a notification: {e}"))?;
    let summary = notification.title.as_str();
    let body = body_text(notification);
    let actions_list: Vec<&str> = if notification.href.is_some() {
        vec!["default"]
    } else {
        Vec::new()
    };
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    hints.insert("suppress-sound", Value::from(notification.silent));
    let id: u32 = proxy
        .call_method(
            "Notify",
            &(
                "trayscripter",
                0u32,
                "",
                summary,
                body.as_str(),
                actions_list,
                hints,
                -1i32,
            ),
        )
        .await
        .map_err(|e| format!("cannot show a notification: {e}"))?
        .body()
        .deserialize::<u32>()
        .map_err(|e| format!("the notification service answered with the wrong shape: {e}"))?;
    let Some(href) = notification.href.as_deref() else {
        return Ok(());
    };
    // The default action is one signal, if it comes at all: a person may
    // never click the notification.
    let clicked = tokio::time::timeout(Duration::from_secs(1), async {
        use futures_util::StreamExt;
        while let Some(message) = actions.next().await {
            let Ok(message) = message else { continue };
            let Ok((signal_id, action)) = message.body().deserialize::<(u32, String)>() else {
                continue;
            };
            if signal_id == id && action == "default" {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    if clicked {
        if let Err(e) = crate::platform::opener().open_url(href) {
            log::warn!("cannot open {href}: {e}");
        }
    }
    Ok(())
}

/// Prepare the platform's notifier at startup, where it needs to be ready
/// before the first notification arrives.
pub fn prepare() {
    #[cfg(target_os = "macos")]
    un::prepare();
}

#[cfg(target_os = "macos")]
pub fn send(notification: &Notification) -> Result<(), String> {
    use std::sync::Once;
    static REFUSED: Once = Once::new();
    // The macOS notifier has a subtitle field of its own: the D-Bus body is
    // one string, so it folds the subtitle in, and doing that here too would
    // show it twice.
    let body = notification.body.clone();
    match un::post(
        &notification.title,
        &body,
        &notification.subtitle,
        notification.href.as_deref(),
        notification.silent,
    ) {
        Some(Ok(())) => Ok(()),
        Some(Err(e)) => {
            // The script host always shows something, so a refusal degrades to
            // its notification while the log says why this app's own did not.
            REFUSED.call_once(|| log::warn!("{e}; falling back to the script host"));
            script_host(notification)
        }
        None => {
            // No in-process notifier: the binary runs outside a bundle. The
            // script host's identity is a fallback, not a silent choice.
            static NO_IDENTITY: std::sync::Once = std::sync::Once::new();
            NO_IDENTITY.call_once(|| {
                log::warn!(
                    "no app bundle: notifications carry the script host's identity; run the bundled app for the app's own"
                )
            });
            script_host(notification)
        }
    }
}

/// The in-process notifier (`src/notify_macos.m`, compiled into the binary).
///
/// Posting from this process is what makes the notification carry the app's own
/// icon and alert style, and a click opens its `href`; a script host's
/// notification carries the script host's identity and cannot be given a link.
#[cfg(target_os = "macos")]
mod un {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};

    extern "C" {
        fn trayscripter_notify_prepare();
        fn trayscripter_notify(
            title: *const c_char,
            body: *const c_char,
            subtitle: *const c_char,
            href: *const c_char,
            silent: c_int,
        ) -> c_int;
    }

    /// Installs the notification delegate while the app starts: a click is only
    /// delivered to a delegate that was in place before the notification was
    /// posted.
    pub fn prepare() {
        unsafe { trayscripter_notify_prepare() }
    }

    /// Post one notification. `None` when the process has no app bundle to post
    /// from, in which case the caller uses the script host instead.
    pub fn post(
        title: &str,
        body: &str,
        subtitle: &str,
        href: Option<&str>,
        silent: bool,
    ) -> Option<Result<(), String>> {
        let text = |value: &str| CString::new(value.replace('\0', "")).unwrap_or_default();
        let title = text(title);
        let body = text(body);
        let subtitle = (!subtitle.is_empty()).then(|| text(subtitle));
        let href = href.map(text);
        let status = unsafe {
            trayscripter_notify(
                title.as_ptr(),
                body.as_ptr(),
                subtitle
                    .as_ref()
                    .map_or(std::ptr::null(), |value| value.as_ptr()),
                href.as_ref()
                    .map_or(std::ptr::null(), |value| value.as_ptr()),
                silent as c_int,
            )
        };
        match status {
            -2 => None,
            0 => Some(Ok(())),
            -3 => Some(Err(
                "macOS has not allowed notifications for Trayscripter: allow them in System Settings → Notifications → Trayscripter".to_string(),
            )),
            -4 => Some(Err(
                "macOS did not accept the notification permission request: start the app the way it is launched for real — `open <path to Trayscripter.app>` or the login agent — not `Contents/MacOS/trayscripter` from a shell".to_string(),
            )),
            _ => Some(Err(
                "cannot show a notification: the notification center refused it (see the log)"
                    .to_string(),
            )),
        }
    }
}

/// `osascript`'s `display notification`, which macOS attributes to Script
/// Editor. Used when the binary runs outside an app bundle, where there is no
/// identity of this app to post from.
#[cfg(target_os = "macos")]
fn script_host(notification: &Notification) -> Result<(), String> {
    use std::sync::Once;
    static NO_HREF: Once = Once::new();
    if notification.href.is_some() {
        NO_HREF.call_once(|| {
            log::warn!(
                "notify href is not supported by the script host: run the bundled app to open links"
            )
        });
    }
    let quote = |value: &str| value.replace('\\', "\\\\").replace('"', "\\\"");
    // The script host has a subtitle field as well: the body must not repeat it.
    let mut script = format!(
        "display notification \"{}\" with title \"{}\"",
        quote(&notification.body),
        quote(&notification.title)
    );
    if !notification.subtitle.is_empty() {
        script.push_str(&format!(" subtitle \"{}\"", quote(&notification.subtitle)));
    }
    if !notification.silent {
        script.push_str(" sound name \"Glass\"");
    }
    let status = std::process::Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map_err(|e| format!("cannot show a notification: osascript: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cannot show a notification: osascript exited with {status}"
        ));
    }
    Ok(())
}

#[cfg(windows)]
pub fn send(notification: &Notification) -> Result<(), String> {
    use std::sync::Once;
    static UNSUPPORTED: Once = Once::new();
    if notification.href.is_some() || notification.silent {
        UNSUPPORTED.call_once(|| log::warn!("notify href and silent are not supported on Windows"));
    }
    let quote = |value: &str| value.replace('\'', "''");
    let text = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $n=New-Object System.Windows.Forms.NotifyIcon; \
         $n.Icon=[System.Drawing.SystemIcons]::Information; $n.Visible=$true; \
         $n.ShowBalloonTip(5000, '{}', '{}', 'Info'); \
         Start-Sleep -Seconds 1; $n.Dispose()",
        quote(&notification.title),
        quote(&body_text(notification))
    );
    let mut process = std::process::Command::new("powershell");
    process.args(["-NoProfile", "-NonInteractive", "-Command", &text]);
    crate::platform::hide_console(&mut process);
    let status = process
        .status()
        .map_err(|e| format!("cannot show a notification: powershell: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cannot show a notification: powershell exited with {status}"
        ));
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn send(_notification: &Notification) -> Result<(), String> {
    Err("notifications are unsupported on this platform".to_string())
}
