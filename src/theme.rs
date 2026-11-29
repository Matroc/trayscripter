//! Light/dark detection and theme text colours.

use std::sync::{mpsc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub fn is_dark(self) -> bool {
        self == Theme::Dark
    }

    pub fn text_color(self) -> [u8; 3] {
        if self.is_dark() {
            [255, 255, 255]
        } else {
            [0, 0, 0]
        }
    }
}

/// How long the first caller waits for the desktop's answer.
///
/// The detector asks the XDG portal over D-Bus, and a session bus whose portal
/// cannot be activated answers only when the bus' own activation timeout
/// expires — tens of seconds. A tray that waits that long at startup, or for
/// every `--dump`, is a tray that hangs, so the guess is made after this bound;
/// the real answer is adopted when it arrives, and the next poll rebuilds.
const DETECT_WAIT: Duration = Duration::from_millis(250);

/// How long a known answer is trusted before the desktop is asked again.
///
/// The tray polls every five seconds, so this is the poll period: a shorter one
/// would ask more often than anyone looks, a longer one would hide a change for
/// that much longer. Callers keep seeing the previous answer while the new
/// question is in flight, so a slow portal never makes a menu flicker.
const ANSWER_TTL: Duration = Duration::from_secs(5);

/// The desktop's preference, asked again whenever the answer has aged out.
#[derive(Default)]
struct Detector {
    /// The question in flight, and whether a caller has already waited for it.
    attempt: Option<mpsc::Receiver<Theme>>,
    waited: bool,
    /// The last answer and when it was adopted.
    answer: Option<(Theme, Instant)>,
}

impl Detector {
    /// The theme, waiting at most `wait` for an answer nobody has waited for
    /// yet, and asking again once the known answer is older than `ttl`.
    fn current(
        &mut self,
        ttl: Duration,
        wait: Duration,
        start: impl FnOnce() -> mpsc::Receiver<Theme>,
    ) -> Theme {
        let stale = self
            .answer
            .is_some_and(|(_, adopted)| adopted.elapsed() >= ttl);
        match self.answer {
            Some((theme, _)) if !stale => return theme,
            // Nothing is known and nothing is being asked.
            None if self.attempt.is_none() => self.attempt = Some(start()),
            Some(_) if self.attempt.is_none() => {
                // The answer aged out: ask again, and keep showing the old one
                // until the desktop answers.
                self.attempt = Some(start());
                self.waited = false;
            }
            _ => {}
        }
        let Some(receiver) = self.attempt.as_ref() else {
            return Theme::Light;
        };
        // Only the first caller waits: a repaint loop must not block on a bus
        // that will never answer. Once the wait is spent, the answer is picked
        // up whenever it lands.
        let received = if self.waited {
            receiver.try_recv().ok()
        } else {
            receiver.recv_timeout(wait).ok()
        };
        self.waited = true;
        match received {
            Some(theme) => {
                self.answer = Some((theme, Instant::now()));
                self.attempt = None;
                theme
            }
            // Nothing new yet: the previous answer is the best one there is.
            None => self.answer.map_or(Theme::Light, |(theme, _)| theme),
        }
    }
}

static DETECTOR: LazyLock<Mutex<Detector>> = LazyLock::new(|| Mutex::new(Detector::default()));

pub fn current() -> Theme {
    let mut detector = DETECTOR.lock().unwrap_or_else(|poison| poison.into_inner());
    detector.current(ANSWER_TTL, DETECT_WAIT, || {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(detect());
        });
        receiver
    })
}

/// The desktop's own answer, or the light theme when it cannot be asked.
fn detect() -> Theme {
    imp::detect().unwrap_or(Theme::Light)
}

/// The desktop's setting, read where the platform keeps it.
///
/// Each platform asks its own source: the portal on Linux (the same D-Bus
/// interface the screenshot code already speaks, so no extra client), the
/// preference domain on macOS, the personalisation value in the registry on
/// Windows. `None` is "could not ask", which the caller treats as light.
#[cfg(target_os = "linux")]
mod imp {
    use super::Theme;

    pub(super) fn detect() -> Option<Theme> {
        crate::portal::runtime().block_on(async {
            let connection = zbus::Connection::session().await.ok()?;
            let proxy = zbus::Proxy::new(
                &connection,
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings",
            )
            .await
            .ok()?;
            let value: zbus::zvariant::OwnedValue = proxy
                .call("ReadOne", &("org.freedesktop.appearance", "color-scheme"))
                .await
                .ok()?;
            // `org.freedesktop.appearance color-scheme`: 0 no preference,
            // 1 prefers dark, 2 prefers light.
            let scheme = u32::try_from(value).ok()?;
            Some(match scheme {
                1 => Theme::Dark,
                2 => Theme::Light,
                _ => Theme::Light,
            })
        })
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Theme;

    pub(super) fn detect() -> Option<Theme> {
        // The key is absent in the light theme, and `defaults` then exits 1
        // with nothing on stdout.
        let output = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .ok()?;
        let answer = String::from_utf8_lossy(&output.stdout);
        Some(if answer.trim().eq_ignore_ascii_case("dark") {
            Theme::Dark
        } else {
            Theme::Light
        })
    }
}

#[cfg(windows)]
mod imp {
    use super::Theme;

    /// `AppsUseLightTheme`: DWORD 0 is dark, 1 light.
    pub(super) fn detect() -> Option<Theme> {
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
        let name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
        let mut value: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: both strings are NUL-terminated and outlive the call; the
        // output buffer is a `u32` and its size is that of a `u32`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        (status == 0).then_some(if value == 0 {
            Theme::Dark
        } else {
            Theme::Light
        })
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    use super::Theme;

    pub(super) fn detect() -> Option<Theme> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// A bus that never answers must not hold a repaint: the first caller waits
    /// its bound, every later one answers at once, and the light theme is the
    /// guess until the real answer arrives.
    #[test]
    fn a_silent_desktop_does_not_hold_the_caller() {
        let (_sender, receiver) = channel();
        let mut detector = Detector::default();
        let started = std::time::Instant::now();
        assert_eq!(
            detector.current(
                Duration::from_secs(60),
                Duration::from_millis(50),
                move || receiver
            ),
            Theme::Light
        );
        assert!(started.elapsed() >= Duration::from_millis(50));
        // No sender is left, so every later call answers immediately.
        let started = std::time::Instant::now();
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::from_millis(50), || {
                unreachable!("a question is already in flight")
            }),
            Theme::Light
        );
        assert!(started.elapsed() < Duration::from_millis(10));
    }

    /// The answer is adopted when it lands, whether it arrives within the bound
    /// or long after it.
    #[test]
    fn a_late_answer_replaces_the_guess() {
        let (sender, receiver) = channel();
        let mut detector = Detector::default();
        assert_eq!(
            detector.current(
                Duration::from_secs(60),
                Duration::from_millis(5),
                move || receiver
            ),
            Theme::Light
        );
        sender.send(Theme::Dark).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::from_millis(5), || {
                unreachable!("a question is already in flight")
            }),
            Theme::Dark
        );
        assert!(started.elapsed() < Duration::from_millis(10));
        // And the answer is remembered.
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::from_millis(0), || {
                unreachable!("the answer is known")
            }),
            Theme::Dark
        );
    }

    /// A known answer is trusted for the poll period, then asked again. The old
    /// one keeps being answered while the new question is in flight, and the new
    /// one replaces it when it lands.
    #[test]
    fn a_cached_answer_expires_after_its_lifetime() {
        let mut detector = Detector::default();
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::from_millis(1), || {
                let (sender, receiver) = channel();
                sender.send(Theme::Dark).unwrap();
                receiver
            }),
            Theme::Dark
        );
        // Inside the lifetime the answer is reused without asking at all.
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::ZERO, || {
                unreachable!("the answer is still trusted")
            }),
            Theme::Dark
        );
        // Past it the desktop is asked again, and the new answer wins.
        assert_eq!(
            detector.current(Duration::ZERO, Duration::from_millis(1), || {
                let (sender, receiver) = channel();
                sender.send(Theme::Light).unwrap();
                receiver
            }),
            Theme::Light
        );
    }

    /// An answer inside the bound is used straight away.
    #[test]
    fn a_prompt_answer_is_used_at_once() {
        let mut detector = Detector::default();
        assert_eq!(
            detector.current(Duration::from_secs(60), Duration::from_secs(1), || {
                let (sender, receiver) = channel();
                sender.send(Theme::Dark).unwrap();
                receiver
            }),
            Theme::Dark
        );
    }
}
