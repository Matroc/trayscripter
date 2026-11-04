use crate::model::Params;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Pick the light or dark value from a `light,dark` parameter.
pub fn color(params: &Params, key: &str) -> Option<String> {
    let (light, dark) = params.colors(key)?;
    let value = if current().is_dark() { dark } else { light };
    (!value.is_empty()).then_some(value)
}

/// Parse a CSS-style `#rgb`/`#rrggbb` colour.
pub fn parse_hex_color(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().trim_start_matches('#');
    match value.len() {
        3 => {
            let mut out = [0u8; 3];
            for (i, c) in value.chars().enumerate() {
                let digit = c.to_digit(16)? as u8;
                out[i] = digit * 17;
            }
            Some(out)
        }
        6 => {
            let mut out = [0u8; 3];
            for (i, chunk) in value.as_bytes().chunks(2).enumerate() {
                out[i] = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
            }
            Some(out)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_and_long_hex() {
        assert_eq!(parse_hex_color("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex_color("00ff80"), Some([0, 255, 128]));
        assert_eq!(parse_hex_color("nope"), None);
    }
}
