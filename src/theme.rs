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

pub fn current() -> Theme {
    match dark_light::detect() {
        Ok(dark_light::Mode::Dark) => Theme::Dark,
        Ok(dark_light::Mode::Light | dark_light::Mode::Unspecified) | Err(_) => Theme::Light,
    }
}
