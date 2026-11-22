//! Light/dark detection and theme text colours.

use std::sync::{mpsc, LazyLock, Mutex};
use std::time::Duration;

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

/// The desktop's preference, asked once and remembered.
#[derive(Default)]
struct Detector {
    /// The question in flight, and whether a caller has already waited for it.
    attempt: Option<mpsc::Receiver<Theme>>,
    waited: bool,
    answer: Option<Theme>,
}

impl Detector {
    /// The theme, waiting at most `wait` for an answer nobody has waited for
    /// yet.
    fn current(&mut self, wait: Duration, start: impl FnOnce() -> mpsc::Receiver<Theme>) -> Theme {
        if let Some(theme) = self.answer {
            return theme;
        }
        if self.attempt.is_none() {
            self.attempt = Some(start());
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
                self.answer = Some(theme);
                self.attempt = None;
                theme
            }
            None => Theme::Light,
        }
    }
}

static DETECTOR: LazyLock<Mutex<Detector>> = LazyLock::new(|| Mutex::new(Detector::default()));

pub fn current() -> Theme {
    let mut detector = DETECTOR.lock().unwrap_or_else(|poison| poison.into_inner());
    detector.current(DETECT_WAIT, || {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(detect());
        });
        receiver
    })
}

/// The desktop's own answer, or the light theme when it cannot be asked.
fn detect() -> Theme {
    match dark_light::detect() {
        Ok(dark_light::Mode::Dark) => Theme::Dark,
        Ok(dark_light::Mode::Light | dark_light::Mode::Unspecified) | Err(_) => Theme::Light,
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
            detector.current(Duration::from_millis(50), move || receiver),
            Theme::Light
        );
        assert!(started.elapsed() >= Duration::from_millis(50));
        // No sender is left, so every later call answers immediately.
        let started = std::time::Instant::now();
        assert_eq!(
            detector.current(Duration::from_millis(50), || {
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
            detector.current(Duration::from_millis(5), move || receiver),
            Theme::Light
        );
        sender.send(Theme::Dark).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            detector.current(Duration::from_millis(5), || {
                unreachable!("a question is already in flight")
            }),
            Theme::Dark
        );
        assert!(started.elapsed() < Duration::from_millis(10));
        // And the answer is remembered.
        assert_eq!(
            detector.current(Duration::from_millis(0), || {
                unreachable!("the answer is known")
            }),
            Theme::Dark
        );
    }

    /// An answer inside the bound is used straight away.
    #[test]
    fn a_prompt_answer_is_used_at_once() {
        let mut detector = Detector::default();
        assert_eq!(
            detector.current(Duration::from_secs(1), || {
                let (sender, receiver) = channel();
                sender.send(Theme::Dark).unwrap();
                receiver
            }),
            Theme::Dark
        );
    }
}
