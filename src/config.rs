use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::str::FromStr;

use evdev::Key;

pub const TABLET_BUTTONS: usize = 14;
pub const PEN_SLOTS: usize = 16;
pub const STRIP_ZONES: usize = 10;
pub const MAX_COMBO: usize = 4;

const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_LINES: usize = 1024;
const MAX_LINE_BYTES: usize = 512;
const RAW_AXIS_MAX: i32 = 65535;
const MAX_DESKTOP_PX: i32 = 65535;

pub type Rect = [i32; 4];

#[derive(Clone, Copy)]
pub struct Combo {
    keys: [Key; MAX_COMBO],
    len: u8,
}

impl Combo {
    pub const EMPTY: Combo = Combo {
        keys: [Key::KEY_RESERVED; MAX_COMBO],
        len: 0,
    };

    pub fn keys(&self) -> &[Key] {
        &self.keys[..self.len as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn parse(spec: &str) -> Result<Combo, String> {
        let mut combo = Combo::EMPTY;
        for name in spec.split('+').map(str::trim).filter(|n| !n.is_empty()) {
            if combo.len as usize == MAX_COMBO {
                return Err(format!("at most {MAX_COMBO} keys per combination"));
            }
            let key = Key::from_str(name)
                .map_err(|_| format!("unknown key: {name:?} (see --list-keys)"))?;
            combo.keys[combo.len as usize] = key;
            combo.len += 1;
        }
        Ok(combo)
    }
}

pub struct Config {
    pub tablet: [Combo; TABLET_BUTTONS],
    pub pen: [Combo; PEN_SLOTS],
    pub strip: [Combo; STRIP_ZONES],
    pub tablet_area: Rect,
    pub screen: Rect,
    pub desktop: [i32; 2],
    pub swap_axes: bool,
    pub invert_x: bool,
    pub invert_y: bool,
    pub pressure_base: i32,
    pub pressure_threshold: i32,
    pub pressure_scale: i32,
    pub repeat_delay_ms: u64,
    pub repeat_rate_hz: u32,
    pub strip_enabled: bool,
    pub strip_area: Rect,
}

impl Default for Config {
    fn default() -> Self {
        let mut tablet = [Combo::EMPTY; TABLET_BUTTONS];
        for (id, spec) in [
            (0, "KEY_TAB"),
            (1, "KEY_SPACE"),
            (2, "KEY_LEFTALT"),
            (3, "KEY_LEFTCTRL"),
            (4, "KEY_SCROLLDOWN"),
            (5, "KEY_SCROLLUP"),
            (6, "KEY_LEFTBRACE"),
            (7, "KEY_LEFTCTRL+KEY_KPMINUS"),
            (8, "KEY_LEFTCTRL+KEY_KPPLUS"),
            (9, "KEY_E"),
            (12, "KEY_B"),
            (13, "KEY_RIGHTBRACE"),
        ] {
            tablet[id] = Combo::parse(spec).expect("invalid default combination");
        }

        let mut pen = [Combo::EMPTY; PEN_SLOTS];
        pen[4] = Combo::parse("BTN_STYLUS").expect("invalid default combination");
        pen[6] = Combo::parse("BTN_STYLUS2").expect("invalid default combination");

        Config {
            tablet,
            pen,
            strip: [Combo::EMPTY; STRIP_ZONES],
            tablet_area: [0, 0, 4096, 4096],
            screen: [0, 0, 4096, 4096],
            desktop: [4096, 4096],
            swap_axes: false,
            invert_x: false,
            invert_y: false,
            pressure_base: 1740,
            pressure_threshold: 600,
            pressure_scale: 2,
            repeat_delay_ms: 300,
            repeat_rate_hz: 30,
            strip_enabled: false,
            strip_area: [0, 0, 4096, 300],
        }
    }
}

impl Config {
    /// Largest pressure value `normalize_pressure` can produce.
    pub fn pressure_max(&self) -> i32 {
        self.pressure_base
            .saturating_mul(self.pressure_scale)
            .max(1)
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("{}: {e}", path.display()))?;

        if !meta.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!(
                "{}: larger than {MAX_FILE_BYTES} bytes",
                path.display()
            ));
        }
        // As root, accept only a root-owned config that group and others cannot write.
        if unsafe { libc::geteuid() } == 0 && (meta.uid() != 0 || meta.mode() & 0o022 != 0) {
            return Err(format!(
                "{}: refused, must be owned by root and not writable by group or others",
                path.display()
            ));
        }

        let mut text = String::new();
        file.take(MAX_FILE_BYTES)
            .read_to_string(&mut text)
            .map_err(|e| format!("{}: {e}", path.display()))?;

        let mut config = Config::default();
        config.apply(&text)?;
        config.validate()?;
        Ok(config)
    }

    fn apply(&mut self, text: &str) -> Result<(), String> {
        for (n, raw_line) in text.lines().enumerate() {
            let number = n + 1;
            if number > MAX_LINES {
                return Err(format!("more than {MAX_LINES} lines"));
            }
            if raw_line.len() > MAX_LINE_BYTES {
                return Err(format!("line {number}: over {MAX_LINE_BYTES} bytes"));
            }

            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("line {number}: expected 'key = value'"))?;

            self.set(key.trim(), value.trim())
                .map_err(|e| format!("line {number}: {e}"))?;
        }
        Ok(())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "tablet_area" => self.tablet_area = parse_rect(value, RAW_AXIS_MAX)?,
            "strip.area" => self.strip_area = parse_rect(value, RAW_AXIS_MAX)?,
            "screen" => self.screen = parse_geometry(value)?,
            "desktop" => {
                let g = parse_geometry(value)?;
                self.desktop = [g[2], g[3]];
            }
            "swap_axes" => self.swap_axes = parse_bool(value)?,
            "invert_x" => self.invert_x = parse_bool(value)?,
            "invert_y" => self.invert_y = parse_bool(value)?,
            "strip.enabled" => self.strip_enabled = parse_bool(value)?,
            "pressure_base" => self.pressure_base = parse_int(value, 1, 65535)?,
            "pressure_threshold" => self.pressure_threshold = parse_int(value, 0, 65535)?,
            "pressure_scale" => self.pressure_scale = parse_int(value, 1, 64)?,
            "repeat_delay_ms" => self.repeat_delay_ms = u64::from(parse_u32(value, 5000)?),
            "repeat_rate_hz" => self.repeat_rate_hz = parse_u32(value, 250)?,
            _ => {
                let (prefix, index) = key
                    .split_once('.')
                    .ok_or_else(|| format!("unknown setting: {key:?}"))?;
                let slot = match prefix {
                    "button" => slot_of(index, TABLET_BUTTONS)?,
                    "pen" => slot_of(index, PEN_SLOTS)?,
                    "strip" => slot_of(index, STRIP_ZONES)?,
                    _ => return Err(format!("unknown setting: {key:?}")),
                };
                let combo = Combo::parse(value)?;
                match prefix {
                    "button" => self.tablet[slot] = combo,
                    "pen" => self.pen[slot] = combo,
                    _ => self.strip[slot] = combo,
                }
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        check_rect(&self.tablet_area, "tablet_area")?;
        check_rect(&self.strip_area, "strip.area")?;
        if self.desktop[0] < 1 || self.desktop[1] < 1 {
            return Err("desktop must be at least 1x1".into());
        }
        if self.screen[2] < 1 || self.screen[3] < 1 {
            return Err("screen must be at least 1x1".into());
        }
        if self.screen[0] + self.screen[2] > self.desktop[0]
            || self.screen[1] + self.screen[3] > self.desktop[1]
        {
            return Err("screen does not fit inside desktop".into());
        }
        if self.strip_enabled && self.strip.iter().all(Combo::is_empty) {
            return Err("strip.enabled with no keys bound in strip.N".into());
        }
        Ok(())
    }
}

fn slot_of(index: &str, limit: usize) -> Result<usize, String> {
    let n: usize = index
        .parse()
        .map_err(|_| format!("invalid index: {index:?}"))?;
    if n >= limit {
        return Err(format!("index {n} out of range 0..{}", limit - 1));
    }
    Ok(n)
}

fn parse_int(value: &str, min: i32, max: i32) -> Result<i32, String> {
    let n: i32 = value
        .parse()
        .map_err(|_| format!("invalid number: {value:?}"))?;
    if n < min || n > max {
        return Err(format!("{n} out of range {min}..{max}"));
    }
    Ok(n)
}

fn parse_u32(value: &str, max: u32) -> Result<u32, String> {
    let n: u32 = value
        .parse()
        .map_err(|_| format!("invalid number: {value:?}"))?;
    if n > max {
        return Err(format!("{n} is over the maximum of {max}"));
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
fn parse_rect(value: &str, max: i32) -> Result<Rect, String> {
    let mut rect = [0i32; 4];
    let mut parts = value.split(',');
    for slot in &mut rect {
        let part = parts.next().ok_or("expected x0,y0,x1,y1")?;
        *slot = parse_int(part.trim(), 0, max)?;
    }
    if parts.next().is_some() {
        return Err("expected exactly 4 numbers".into());
    }
    Ok(rect)
}

/// "WIDTHxHEIGHT+X+Y" in xrandr format; the offset is optional.
fn parse_geometry(value: &str) -> Result<Rect, String> {
    let (size, offset) = match value.split_once('+') {
        Some((size, rest)) => {
            let (x, y) = rest.split_once('+').ok_or("expected WxH+X+Y")?;
            (
                size,
                [
                    parse_int(x.trim(), 0, MAX_DESKTOP_PX)?,
                    parse_int(y.trim(), 0, MAX_DESKTOP_PX)?,
                ],
            )
        }
        None => (value, [0, 0]),
    };
    let (w, h) = size.trim().split_once('x').ok_or("expected WIDTHxHEIGHT")?;
    Ok([
        offset[0],
        offset[1],
        parse_int(w.trim(), 1, MAX_DESKTOP_PX)?,
        parse_int(h.trim(), 1, MAX_DESKTOP_PX)?,
    ])
}

fn check_rect(rect: &Rect, name: &str) -> Result<(), String> {
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err(format!("{name}: x1 and y1 must be greater than x0 and y0"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        let mut config = Config::default();
        config.apply(text)?;
        config.validate()?;
        Ok(config)
    }

    #[test]
    fn defaults_match_the_original_driver() {
        let config = Config::default();
        assert_eq!(config.tablet[0].keys(), &[Key::KEY_TAB]);
        assert_eq!(
            config.tablet[7].keys(),
            &[Key::KEY_LEFTCTRL, Key::KEY_KPMINUS]
        );
        assert!(config.tablet[10].is_empty());
        assert_eq!(config.pen[6].keys(), &[Key::BTN_STYLUS2]);
        assert_eq!(config.pressure_max(), 3480);
    }

    #[test]
    fn reads_xrandr_geometry() {
        let config = parse("desktop = 4240x1134\nscreen = 1680x1050+2560+84").unwrap();
        assert_eq!(config.desktop, [4240, 1134]);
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
            "strip.enabled = true",
        ] {
            assert!(parse(text).is_err(), "should reject: {text:?}");
        }
    }

    #[test]
    fn accepts_comments_and_whitespace() {
        let config = parse("  # comment\n\nbutton.0=KEY_A  # trailing\n").unwrap();
        assert_eq!(config.tablet[0].keys(), &[Key::KEY_A]);
    }
}
