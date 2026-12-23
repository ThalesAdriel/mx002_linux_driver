use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::{Duration, Instant};

use evdev::{
    uinput::VirtualDeviceBuilder, AbsInfo, AbsoluteAxisType, AttributeSet, EventType, InputEvent,
    Key, UinputAbsSetup,
};

use crate::config::{Combo, Config};

const PRESSED: i32 = 1;
const RELEASED: i32 = 0;
const HOLD: i32 = 2;

/// Ids 10, 11, 14 and 15 are never emitted: held at 1 (released).
const UNUSED_BUTTONS_MASK: u16 = 0xcc00;

/// A uinput device plus the events of the report being processed.
struct Output {
    file: File,
    events: Vec<InputEvent>,
}

impl Output {
    fn new<'a>(
        combos: impl Iterator<Item = &'a Combo>,
        extra: &'a [Key],
        axes: &[(AbsoluteAxisType, i32)],
    ) -> io::Result<Self> {
        let keys: AttributeSet<Key> = combos.flatten().chain(extra).copied().collect();
        let mut builder = VirtualDeviceBuilder::new()?.name("virtual_tablet");
        for (axis, max) in axes {
            let info = AbsInfo::new(0, 0, *max, 0, 0, 1);
            builder = builder.with_absolute_axis(&UinputAbsSetup::new(*axis, info))?;
        }
        let device = builder.with_keys(&keys)?.build()?;
        // The kernel keeps the device for as long as a descriptor is open.
        let fd = unsafe { BorrowedFd::borrow_raw(device.as_raw_fd()) }.try_clone_to_owned()?;
        Ok(Output {
            file: fd.into(),
            events: Vec::with_capacity(64),
        })
    }

    fn push(&mut self, kind: EventType, code: u16, value: i32) {
        self.events.push(InputEvent::new(kind, code, value));
    }

    fn push_keys<'a>(&mut self, keys: impl IntoIterator<Item = &'a Key>, state: i32) {
        for key in keys {
            self.push(EventType::KEY, key.code(), state);
        }
    }

    /// One write per report, SYN_REPORT included. Events stay queued on failure.
    fn flush(&mut self) -> io::Result<()> {
        if self.events.is_empty() {
            return Ok(());
        }
        self.push(EventType::SYNCHRONIZATION, 0, 0);
        // InputEvent is a transparent wrapper around the kernel's input_event.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                self.events.as_ptr().cast::<u8>(),
                size_of_val(&self.events[..]),
            )
        };
        let written = self.file.write_all(bytes);
        self.events.pop();
        written.map(|()| self.events.clear())
    }
}

pub struct DeviceDispatcher {
    config: Config,
    pen: Output,
    keyboard: Output,
    repeat_delay: Duration,
    repeat_period: Option<Duration>,
    repeat_at: [Option<Instant>; 14],
    last_buttons: u16,
    last_pen_button: u8,
    last_abs: [i32; 3],
    was_touching: bool,
    active_zone: Option<usize>,
}

impl DeviceDispatcher {
    pub fn new(config: Config) -> io::Result<Self> {
        Ok(DeviceDispatcher {
            pen: Output::new(
                config.pen.iter(),
                &[
                    Key::BTN_TOOL_PEN,
                    Key::BTN_TOUCH,
                    Key::BTN_LEFT,
                    Key::BTN_RIGHT,
                ],
                &[
                    (AbsoluteAxisType::ABS_X, config.desktop[2] - 1),
                    (AbsoluteAxisType::ABS_Y, config.desktop[3] - 1),
                    (
                        AbsoluteAxisType::ABS_PRESSURE,
                        config.pressure_base * config.pressure_scale,
                    ),
                ],
            )?,
            keyboard: Output::new(config.tablet.iter().chain(&config.strip), &[], &[])?,
            repeat_delay: Duration::from_millis(config.repeat_delay_ms as u64),
            repeat_period: 1_000_000u64
                .checked_div(config.repeat_rate_hz as u64)
                .map(Duration::from_micros),
            repeat_at: [None; 14],
            last_buttons: u16::MAX,
            last_pen_button: 0,
            last_abs: [i32::MIN; 3],
            was_touching: false,
            active_zone: None,
            config,
        })
    }

    /// A field is read only when the device delivered enough bytes.
    pub fn dispatch(&mut self, report: &[u8]) -> io::Result<()> {
        if let Some(&[low, high]) = report.get(11..13) {
            self.tablet_buttons(u16::from_be_bytes([high, low]) | UNUSED_BUTTONS_MASK);
        }
        if let Some(&raw) = report.get(9) {
            self.pen_button(raw);
        }
        if let [_, xh, xl, yh, yl, ph, pl, ..] = *report {
            let [x, y, pressure] =
                [[xh, xl], [yh, yl], [ph, pl]].map(|b| i32::from(u16::from_be_bytes(b)));
            self.pen_motion(x, y, pressure);
        }
        self.keyboard.flush()?;
        self.pen.flush()
    }

    fn pen_motion(&mut self, x: i32, y: i32, raw_pressure: i32) {
        let pressure = normalize_pressure(raw_pressure, &self.config);
        let touching = pressure > 0;

        if self.config.strip_enabled {
            let zone = strip_zone(self.config.strip_area, x, y).filter(|_| touching);
            self.set_active_zone(zone);
            if zone.is_some() {
                return self.set_touch(false);
            }
        }

        let config = &self.config;
        let [x0, y0, x1, y1] = config.tablet_area;
        let (mut across, mut down) = ((x, x0, x1), (y, y0, y1));
        if config.swap_axes {
            (across, down) = (down, across);
        }
        let [left, top, width, height] = config.screen;
        let mapped = [
            left + scale(across, width, config.invert_x),
            top + scale(down, height, config.invert_y),
            pressure,
        ];
        let codes = [
            AbsoluteAxisType::ABS_X,
            AbsoluteAxisType::ABS_Y,
            AbsoluteAxisType::ABS_PRESSURE,
        ];
        for ((last, value), code) in self.last_abs.iter_mut().zip(mapped).zip(codes) {
            if *last != value {
                *last = value;
                self.pen.push(EventType::ABSOLUTE, code.0, value);
            }
        }
        self.set_touch(touching);
    }

    fn set_touch(&mut self, touching: bool) {
        if touching != self.was_touching {
            self.was_touching = touching;
            self.pen.push_keys([&Key::BTN_TOUCH], touching.into());
        }
    }

    fn pen_button(&mut self, raw: u8) {
        if raw != self.last_pen_button {
            let combo = |raw: u8| self.config.pen.get(raw as usize).map_or(&[][..], |c| c);
            let (previous, next) = (combo(self.last_pen_button), combo(raw));
            // Do not release keys that the next combination still holds down.
            let dropped = previous.iter().filter(|key| !next.contains(key));
            self.pen.push_keys(dropped, RELEASED);
            self.pen.push_keys(next, PRESSED);
            self.last_pen_button = raw;
        }
    }

    /// Bits are active low: a cleared bit is a button held down.
    fn tablet_buttons(&mut self, flags: u16) {
        let involved = !(flags & self.last_buttons);
        if involved == 0 {
            return;
        }
        let now = Instant::now();
        for id in (0..self.repeat_at.len()).filter(|id| involved & (1 << id) != 0) {
            let is_pressed = flags & (1 << id) == 0;
            let was_pressed = self.last_buttons & (1 << id) == 0;
            let (state, wait) = match (was_pressed, is_pressed) {
                (false, _) => (PRESSED, self.repeat_delay),
                (_, false) => (RELEASED, Duration::ZERO),
                _ if self.repeat_at[id].is_some_and(|at| now >= at) => {
                    (HOLD, self.repeat_period.unwrap_or_default())
                }
                _ => continue,
            };
            self.keyboard.push_keys(&self.config.tablet[id], state);
            self.repeat_at[id] = self.repeat_period.map(|_| now + wait);
        }
        self.last_buttons = flags;
    }

    fn set_active_zone(&mut self, next: Option<usize>) {
        if next != self.active_zone {
            for (zone, state) in [(self.active_zone, RELEASED), (next, PRESSED)] {
                let keys = zone.map(|zone| &self.config.strip[zone]);
                self.keyboard.push_keys(keys.into_iter().flatten(), state);
            }
            self.active_zone = next;
        }
    }
}

/// Clamp a raw coordinate to its range and stretch that over `size` pixels.
fn scale((raw, min, max): (i32, i32, i32), size: i32, invert: bool) -> i32 {
    let raw = raw.clamp(min, max);
    let offset = if invert { max - raw } else { raw - min };
    // Both factors fit in 16 bits, so the product fits in 32.
    (offset as u32 * (size - 1).max(1) as u32 / (max - min) as u32) as i32
}

/// Which of the 10 equal zones along X was hit, if any.
fn strip_zone([x0, y0, x1, y1]: [i32; 4], x: i32, y: i32) -> Option<usize> {
    let inside = (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
    inside.then(|| ((x - x0) * 10 / (x1 - x0 + 1)) as usize)
}

/// Zero inside the proximity band; past it, depth times the scale.
fn normalize_pressure(raw: i32, config: &Config) -> i32 {
    match config.pressure_base - raw {
        depth if depth <= config.pressure_threshold => 0,
        depth => depth * config.pressure_scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_covers_the_whole_range() {
        let mapped = [0, 2048, 4096].map(|raw| scale((raw, 0, 4096), 4096, false));
        assert_eq!(mapped, [0, 2047, 4095]);
    }

    #[test]
    fn scale_crops_the_area_and_clamps_outside_it() {
        let mapped = [1000, 3000, 0, 65535].map(|raw| scale((raw, 1000, 3000), 1000, false));
        assert_eq!(mapped, [0, 999, 0, 999]);
    }

    #[test]
    fn scale_inverts() {
        assert_eq!(
            [0, 100].map(|raw| scale((raw, 0, 100), 101, true)),
            [100, 0]
        );
    }

    /// The 32-bit arithmetic must agree with 64 bits up to the largest limits.
    #[test]
    fn scale_never_overflows() {
        for (min, max, size) in [
            (0, 65535, 65535),
            (0, 1, 65535),
            (65534, 65535, 1),
            (7, 60000, 65521),
        ] {
            for raw in 0..=65535 {
                let offset = i64::from(raw.clamp(min, max) - min);
                let expected = offset * i64::from((size - 1).max(1)) / i64::from(max - min);
                assert_eq!(i64::from(scale((raw, min, max), size, false)), expected);
            }
        }
    }

    #[test]
    fn pressure_is_zero_within_the_threshold() {
        let config = Config::parse("").unwrap();
        let mapped = [1740, 1140, 1139, 0].map(|raw| normalize_pressure(raw, &config));
        assert_eq!(mapped, [0, 0, 1202, 3480]);
    }

    #[test]
    fn pressure_never_exceeds_the_declared_maximum() {
        let extreme = "pressure_base = 65535\npressure_threshold = 0\npressure_scale = 64";
        for text in ["", extreme] {
            let config = Config::parse(text).unwrap();
            let max = config.pressure_base * config.pressure_scale;
            for raw in 0..=65535 {
                let value = normalize_pressure(raw, &config);
                assert!((0..=max).contains(&value), "raw {raw} -> {value}");
            }
        }
    }

    #[test]
    fn strip_zones_split_the_area_evenly() {
        let area = [100, 0, 1099, 300];
        let zones = [99, 100, 199, 200, 1099, 1100].map(|x| strip_zone(area, x, 300));
        assert_eq!(zones, [None, Some(0), Some(0), Some(1), Some(9), None]);
        assert_eq!(strip_zone(area, 100, 301), None);
        assert_eq!(strip_zone([0, 0, 65535, 1], 65535, 0), Some(9));
    }
}
