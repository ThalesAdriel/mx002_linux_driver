use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::str::FromStr;

use evdev::Key;

const MAX_COMBO: usize = 4;
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_UNITS: i32 = 65535;

/// The installed example doubles as the table of defaults.
pub const DEFAULTS: &str = include_str!("../packaging/mx002.conf");

/// [x0, y0, x1, y1] for tablet areas, [x, y, width, height] for screens.
pub type Rect = [i32; 4];
pub type Combo = Vec<Key>;

#[derive(Default)]
pub struct Config {
    pub tablet: [Combo; 14],
    pub pen: [Combo; 16],
    pub strip: [Combo; 10],
    pub tablet_area: Rect,
    pub screen: Rect,
    pub desktop: Rect,
    pub swap_axes: bool,
    pub invert_x: bool,
    pub invert_y: bool,
    pub pressure_base: i32,
    pub pressure_threshold: i32,
    pub pressure_scale: i32,
    pub repeat_delay_ms: i32,
    pub repeat_rate_hz: i32,
    pub strip_enabled: bool,
    pub strip_area: Rect,
}

impl Config {
    pub fn load(path: &Path) -> Result<Config, String> {
        let read = || {
            let file = File::open(path)?;
            let meta = file.metadata()?;
            // As root, accept only a root-owned config that group and others cannot write.
            let root = unsafe { libc::geteuid() } == 0;
            let problem = if !meta.is_file() {
                "not a regular file"
            } else if meta.len() > MAX_FILE_BYTES {
                "larger than 65536 bytes"
            } else if root && (meta.uid() != 0 || meta.mode() & 0o022 != 0) {
                "refused, must be owned by root and not writable by group or others"
            } else {
                return io::read_to_string(file.take(MAX_FILE_BYTES));
            };
            Err(io::Error::other(problem))
        };
        let text = read().map_err(|e| format!("{}: {e}", path.display()))?;
        Config::parse(&text)
    }

    /// Apply `text` on top of the defaults.
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut config = Config::default();
        config.apply(DEFAULTS)?;
        config.apply(text)?;
        config.validate()?;
        Ok(config)
    }

    fn apply(&mut self, text: &str) -> Result<(), String> {
        for (number, raw) in (1..).zip(text.lines()) {
            let line = raw.split('#').next().unwrap_or("").trim();
            if !line.is_empty() {
                line.split_once('=')
                    .ok_or_else(|| "expected 'key = value'".to_string())
                    .and_then(|(key, value)| self.set(key.trim(), value.trim()))
                    .map_err(|e| format!("line {number}: {e}"))?;
            }
        }
        Ok(())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "tablet_area" => self.tablet_area = parse_area(value)?,
            "strip.area" => self.strip_area = parse_area(value)?,
            "screen" => self.screen = parse_geometry(value)?,
            "desktop" => self.desktop = parse_geometry(value)?,
            "swap_axes" => self.swap_axes = parse_bool(value)?,
            "invert_x" => self.invert_x = parse_bool(value)?,
            "invert_y" => self.invert_y = parse_bool(value)?,
            "strip.enabled" => self.strip_enabled = parse_bool(value)?,
            "pressure_base" => self.pressure_base = parse_int(value, 1, MAX_UNITS)?,
            "pressure_threshold" => self.pressure_threshold = parse_int(value, 0, MAX_UNITS)?,
            "pressure_scale" => self.pressure_scale = parse_int(value, 1, 64)?,
            "repeat_delay_ms" => self.repeat_delay_ms = parse_int(value, 0, 5000)?,
            "repeat_rate_hz" => self.repeat_rate_hz = parse_int(value, 0, 250)?,
            _ => {
                let (slots, index) = match key.split_once('.') {
                    Some(("button", index)) => (&mut self.tablet[..], index),
                    Some(("pen", index)) => (&mut self.pen[..], index),
                    Some(("strip", index)) => (&mut self.strip[..], index),
                    _ => return Err(format!("unknown setting: {key:?}")),
                };
                let last = slots.len() - 1;
                let slot: usize = index
                    .parse()
                    .map_err(|_| format!("invalid index: {index:?}"))?;
                *slots
                    .get_mut(slot)
                    .ok_or_else(|| format!("index {slot} out of range 0..{last}"))? =
                    parse_combo(value)?;
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        for (name, [x0, y0, x1, y1]) in [
            ("tablet_area", self.tablet_area),
            ("strip.area", self.strip_area),
        ] {
            if x1 <= x0 || y1 <= y0 {
                return Err(format!("{name}: x1 and y1 must be greater than x0 and y0"));
            }
        }
        let [x, y, width, height] = self.screen;
        if x + width > self.desktop[2] || y + height > self.desktop[3] {
            return Err("screen does not fit inside desktop".into());
        }
        if self.strip_enabled && self.strip.iter().all(Vec::is_empty) {
            return Err("strip.enabled with no keys bound in strip.N".into());
        }
        Ok(())
    }
}

fn parse_combo(value: &str) -> Result<Combo, String> {
    let names = value.split('+').map(str::trim).filter(|n| !n.is_empty());
    let combo = names
        .map(|n| Key::from_str(n).map_err(|_| format!("unknown key: {n:?} (see --list-keys)")))
        .collect::<Result<Combo, _>>()?;
    if combo.len() > MAX_COMBO {
        return Err(format!("at most {MAX_COMBO} keys per combination"));
    }
    Ok(combo)
}

fn parse_int(value: &str, min: i32, max: i32) -> Result<i32, String> {
    let n = value
        .trim()
        .parse()
        .map_err(|_| format!("invalid number: {value:?}"))?;
    if n < min || n > max {
        return Err(format!("{n} out of range {min}..{max}"));
    }
    Ok(n)
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" | "yes" | "on" | "1" => Ok(true),
        "false" | "no" | "off" | "0" => Ok(false),
        _ => Err(format!("invalid boolean: {value:?}")),
    }
}

/// "x0,y0,x1,y1" in raw tablet units.
fn parse_area(value: &str) -> Result<Rect, String> {
    let numbers: Vec<i32> = value
        .split(',')
        .map(|part| parse_int(part, 0, MAX_UNITS))
        .collect::<Result<_, _>>()?;
    Rect::try_from(numbers).map_err(|_| "expected x0,y0,x1,y1".into())
}

/// "WIDTHxHEIGHT+X+Y" in xrandr format; the offset is optional.
fn parse_geometry(value: &str) -> Result<Rect, String> {
    let (size, offset) = value.split_once('+').unwrap_or((value, "0+0"));
    let (x, y) = offset.split_once('+').ok_or("expected WxH+X+Y")?;
    let (w, h) = size.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
    Ok([
        parse_int(x, 0, MAX_UNITS)?,
        parse_int(y, 0, MAX_UNITS)?,
        parse_int(w, 1, MAX_UNITS)?,
        parse_int(h, 1, MAX_UNITS)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_original_driver() {
        let config = Config::parse("").unwrap();
        assert_eq!(config.tablet[0], [Key::KEY_TAB]);
        assert_eq!(config.tablet[7], [Key::KEY_LEFTCTRL, Key::KEY_KPMINUS]);
        assert!(config.tablet[10].is_empty());
        assert_eq!(config.pen[6], [Key::BTN_STYLUS2]);
        assert_eq!(config.pressure_base * config.pressure_scale, 3480);
    }

    #[test]
    fn reads_xrandr_geometry() {
        let config = Config::parse("desktop = 4240x1134\nscreen = 1680x1050+2560+84").unwrap();
        assert_eq!(config.desktop[2..], [4240, 1134]);
        assert_eq!(config.screen, [2560, 84, 1680, 1050]);
    }

    #[test]
    fn rejects_malformed_input() {
        for text in [
            "button.0 = KEY_INEXISTENTE",
            "button.14 = KEY_A",
            "pen.16 = KEY_A",
            "strip.10 = KEY_A",
            "button.0 = KEY_A+KEY_B+KEY_C+KEY_D+KEY_E",
            "opcao_inventada = 1",
            "button.abc = KEY_A",
            "sem_igual",
            "pressure_scale = 0",
            "repeat_rate_hz = -1",
            "desktop = 100x100\nscreen = 200x200+0+0",
            "tablet_area = 10,10,10,10",
            "tablet_area = 0,0,10",
            "tablet_area = 0,0,10,10,10",
            "screen = 0x10",
            "strip.enabled = true",
        ] {
            assert!(Config::parse(text).is_err(), "should reject: {text:?}");
        }
    }

    #[test]
    fn accepts_comments_and_whitespace() {
        let config = Config::parse("  # comment\n\nbutton.0=KEY_A  # trailing\n").unwrap();
        assert_eq!(config.tablet[0], [Key::KEY_A]);
    }
}
