use std::io;
use std::time::{Duration, Instant};

use evdev::{
    uinput::{VirtualDevice, VirtualDeviceBuilder},
    AbsInfo, AbsoluteAxisType, AttributeSet, EventType, InputEvent, Key, UinputAbsSetup,
};

use crate::config::{Combo, Config, Rect, PEN_SLOTS, STRIP_ZONES, TABLET_BUTTONS};
use crate::physical_device::REPORT_BYTES;

const PRESSED: i32 = 1;
const RELEASED: i32 = 0;
const HOLD: i32 = 2;

const X_HIGH: usize = 1;
const X_LOW: usize = 2;
const Y_HIGH: usize = 3;
const Y_LOW: usize = 4;
const PRESSURE_HIGH: usize = 5;
const PRESSURE_LOW: usize = 6;
const PEN_BUTTONS: usize = 9;
const TABLET_BUTTONS_LOW: usize = 11;
const TABLET_BUTTONS_HIGH: usize = 12;

/// Ids 10, 11, 14 and 15 are never emitted: held at 1 (released).
const UNUSED_BUTTONS_MASK: u16 = 0xcc00;
const TABLET_BUTTON_IDS: [usize; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13];

pub struct Report {
    bytes: [u8; REPORT_BYTES],
    len: usize,
}

impl Default for Report {
    fn default() -> Self {
        Report {
            bytes: [0; REPORT_BYTES],
            len: 0,
        }
    }
}

impl Report {
    pub fn buffer(&mut self) -> &mut [u8; REPORT_BYTES] {
        &mut self.bytes
    }

    /// A field is read only when the device delivered enough bytes.
    pub fn set_len(&mut self, len: usize) {
        self.len = len.min(REPORT_BYTES);
    }

    fn be16(&self, high: usize, low: usize) -> u16 {
        u16::from(self.bytes[high]) << 8 | u16::from(self.bytes[low])
    }

    fn axes(&self) -> Option<(i32, i32, i32)> {
        (self.len > PRESSURE_LOW).then(|| {
            (
                i32::from(self.be16(X_HIGH, X_LOW)),
                i32::from(self.be16(Y_HIGH, Y_LOW)),
                i32::from(self.be16(PRESSURE_HIGH, PRESSURE_LOW)),
            )
        })
    }

    fn pen_button(&self) -> Option<u8> {
        (self.len > PEN_BUTTONS).then(|| self.bytes[PEN_BUTTONS])
    }

    fn tablet_buttons(&self) -> Option<u16> {
        (self.len > TABLET_BUTTONS_HIGH).then(|| self.be16(TABLET_BUTTONS_HIGH, TABLET_BUTTONS_LOW))
    }
}

/// Integer linear transform from raw tablet units to pixels.
struct Axis {
    in_min: i64,
    in_span: i64,
    out_min: i64,
    out_span: i64,
    invert: bool,
}

impl Axis {
    fn new(in_min: i32, in_max: i32, out_min: i32, out_size: i32, invert: bool) -> Self {
        Axis {
            in_min: in_min as i64,
            in_span: (in_max - in_min).max(1) as i64,
            out_min: out_min as i64,
            out_span: (out_size - 1).max(1) as i64,
            invert,
        }
    }

    fn map(&self, raw: i32) -> i32 {
        let clamped = (raw as i64).clamp(self.in_min, self.in_min + self.in_span);
        let mut offset = clamped - self.in_min;
        if self.invert {
            offset = self.in_span - offset;
        }
        (self.out_min + offset * self.out_span / self.in_span) as i32
    }
}

pub struct DeviceDispatcher {
    pen: VirtualDevice,
    keyboard: VirtualDevice,
    pen_events: Vec<InputEvent>,
    key_events: Vec<InputEvent>,
    tablet_map: [Combo; TABLET_BUTTONS],
    pen_map: [Combo; PEN_SLOTS],
    strip_map: [Combo; STRIP_ZONES],
    axis_x: Axis,
    axis_y: Axis,
    swap_axes: bool,
    pressure_base: i32,
    pressure_threshold: i32,
    pressure_scale: i32,
    repeat_delay: Duration,
    repeat_period: Option<Duration>,
    repeat_at: [Option<Instant>; TABLET_BUTTONS],
    held: u32,
    last_buttons: u16,
    last_pen_button: u8,
    last_abs: [i32; 3],
    was_touching: bool,
    strip_enabled: bool,
    strip_area: Rect,
    active_zone: Option<usize>,
}

impl DeviceDispatcher {
    pub fn new(config: &Config) -> io::Result<Self> {
        let [area_x0, area_y0, area_x1, area_y1] = config.tablet_area;
        let (in_x, in_y) = if config.swap_axes {
            ((area_y0, area_y1), (area_x0, area_x1))
        } else {
            ((area_x0, area_x1), (area_y0, area_y1))
        };
        let [screen_x, screen_y, screen_w, screen_h] = config.screen;

        Ok(DeviceDispatcher {
            pen: build_pen(config)?,
            keyboard: build_keyboard(config)?,
            pen_events: Vec::with_capacity(16),
            key_events: Vec::with_capacity(64),
            tablet_map: config.tablet,
            pen_map: config.pen,
            strip_map: config.strip,
            axis_x: Axis::new(in_x.0, in_x.1, screen_x, screen_w, config.invert_x),
            axis_y: Axis::new(in_y.0, in_y.1, screen_y, screen_h, config.invert_y),
            swap_axes: config.swap_axes,
            pressure_base: config.pressure_base,
            pressure_threshold: config.pressure_threshold,
            pressure_scale: config.pressure_scale,
            repeat_delay: Duration::from_millis(config.repeat_delay_ms),
            repeat_period: (config.repeat_rate_hz > 0)
                .then(|| Duration::from_micros(1_000_000 / config.repeat_rate_hz as u64)),
            repeat_at: [None; TABLET_BUTTONS],
            held: 0,
            last_buttons: u16::MAX,
            last_pen_button: 0,
            last_abs: [i32::MIN; 3],
            was_touching: false,
            strip_enabled: config.strip_enabled,
            strip_area: config.strip_area,
            active_zone: None,
        })
    }

    /// One `emit` per device per report; evdev appends the SYN_REPORT itself.
    pub fn dispatch(&mut self, report: &Report) -> io::Result<()> {
        if let Some(buttons) = report.tablet_buttons() {
            self.tablet_buttons(buttons);
        }
        if let Some(raw) = report.pen_button() {
            self.pen_button(raw);
        }
        if let Some((x, y, pressure)) = report.axes() {
            self.pen_motion(x, y, pressure);
        }

        if !self.key_events.is_empty() {
            self.keyboard.emit(&self.key_events)?;
            self.key_events.clear();
        }
        if !self.pen_events.is_empty() {
            self.pen.emit(&self.pen_events)?;
            self.pen_events.clear();
        }
        Ok(())
    }

    fn pen_motion(&mut self, raw_x: i32, raw_y: i32, raw_pressure: i32) {
        let pressure = normalize_pressure(
            raw_pressure,
            self.pressure_base,
            self.pressure_threshold,
            self.pressure_scale,
        );
        let touching = pressure > 0;

        if self.strip_enabled {
            let zone = self.strip_zone(raw_x, raw_y, touching);
            if zone.is_some() {
                self.set_active_zone(zone);
                self.set_touch(false);
                return;
            }
            self.set_active_zone(None);
        }

        let (raw_a, raw_b) = if self.swap_axes {
            (raw_y, raw_x)
        } else {
            (raw_x, raw_y)
        };
        let mapped = [self.axis_x.map(raw_a), self.axis_y.map(raw_b), pressure];
        const AXES: [AbsoluteAxisType; 3] = [
            AbsoluteAxisType::ABS_X,
            AbsoluteAxisType::ABS_Y,
            AbsoluteAxisType::ABS_PRESSURE,
        ];

        for (slot, value) in mapped.iter().enumerate() {
            if self.last_abs[slot] != *value {
                self.last_abs[slot] = *value;
                self.pen_events
                    .push(InputEvent::new(EventType::ABSOLUTE, AXES[slot].0, *value));
            }
        }
        self.set_touch(touching);
    }

    fn set_touch(&mut self, touching: bool) {
        if touching != self.was_touching {
            self.was_touching = touching;
            let state = if touching { PRESSED } else { RELEASED };
            self.pen_events.push(InputEvent::new(
                EventType::KEY,
                Key::BTN_TOUCH.code(),
                state,
            ));
        }
    }

    fn pen_button(&mut self, raw: u8) {
        if raw == self.last_pen_button {
            return;
        }
        let previous = combo_at(&self.pen_map, self.last_pen_button);
        let next = combo_at(&self.pen_map, raw);
        self.last_pen_button = raw;

        push_release(&mut self.pen_events, &previous, &next);
        push_combo(&mut self.pen_events, &next, PRESSED);
    }

    fn tablet_buttons(&mut self, raw: u16) {
        let flags = raw | UNUSED_BUTTONS_MASK;
        if flags == self.last_buttons && self.held == 0 {
            return;
        }
        let now = Instant::now();

        for id in TABLET_BUTTON_IDS {
            let mask = 1u16 << id;
            let is_pressed = flags & mask == 0;
            let was_pressed = self.last_buttons & mask == 0;
            let combo = self.tablet_map[id];
            if combo.is_empty() {
                continue;
            }

            match (was_pressed, is_pressed) {
                (false, true) => {
                    push_combo(&mut self.key_events, &combo, PRESSED);
                    let delay = self.repeat_delay;
                    self.repeat_at[id] = self.repeat_period.map(|_| now + delay);
                    self.held += 1;
                }
                (true, false) => {
                    push_combo(&mut self.key_events, &combo, RELEASED);
                    self.repeat_at[id] = None;
                    self.held = self.held.saturating_sub(1);
                }
                (true, true) => {
                    if let (Some(at), Some(period)) = (self.repeat_at[id], self.repeat_period) {
                        if now >= at {
                            push_combo(&mut self.key_events, &combo, HOLD);
                            self.repeat_at[id] = Some(now + period);
                        }
                    }
                }
                _ => {}
            }
        }
        self.last_buttons = flags;
    }

    fn strip_zone(&self, x: i32, y: i32, touching: bool) -> Option<usize> {
        let [x0, y0, x1, y1] = self.strip_area;
        if !touching || x < x0 || x > x1 || y < y0 || y > y1 {
            return None;
        }
        let span = (x1 - x0 + 1) as i64;
        let zone = (x - x0) as i64 * STRIP_ZONES as i64 / span;
        Some((zone as usize).min(STRIP_ZONES - 1))
    }

    fn set_active_zone(&mut self, next: Option<usize>) {
        if next == self.active_zone {
            return;
        }
        if let Some(zone) = self.active_zone {
            push_combo(&mut self.key_events, &self.strip_map[zone], RELEASED);
        }
        if let Some(zone) = next {
            push_combo(&mut self.key_events, &self.strip_map[zone], PRESSED);
        }
        self.active_zone = next;
    }
}

/// Zero inside the proximity band; past it, depth times the scale.
fn normalize_pressure(raw: i32, base: i32, threshold: i32, scale: i32) -> i32 {
    match base - raw {
        depth if depth <= threshold => 0,
        depth => depth.saturating_mul(scale),
    }
}

fn combo_at(map: &[Combo; PEN_SLOTS], raw: u8) -> Combo {
    map.get(raw as usize).copied().unwrap_or(Combo::EMPTY)
}

fn push_combo(events: &mut Vec<InputEvent>, combo: &Combo, state: i32) {
    for key in combo.keys() {
        events.push(InputEvent::new(EventType::KEY, key.code(), state));
    }
}

/// Do not release keys that the next combination still holds down.
fn push_release(events: &mut Vec<InputEvent>, previous: &Combo, next: &Combo) {
    for key in previous.keys() {
        if !next.keys().contains(key) {
            events.push(InputEvent::new(EventType::KEY, key.code(), RELEASED));
        }
    }
}

fn key_set<'a>(combos: impl Iterator<Item = &'a Combo>, extra: &[Key]) -> AttributeSet<Key> {
    let mut set = AttributeSet::<Key>::new();
    for combo in combos {
        for key in combo.keys() {
            set.insert(*key);
        }
    }
    for key in extra {
        set.insert(*key);
    }
    set
}

fn build_pen(config: &Config) -> io::Result<VirtualDevice> {
    let axes = [
        (AbsoluteAxisType::ABS_X, config.desktop[0] - 1),
        (AbsoluteAxisType::ABS_Y, config.desktop[1] - 1),
        (AbsoluteAxisType::ABS_PRESSURE, config.pressure_max()),
    ];

    let keys = key_set(
        config.pen.iter(),
        &[
            Key::BTN_TOOL_PEN,
            Key::BTN_TOUCH,
            Key::BTN_LEFT,
            Key::BTN_RIGHT,
        ],
    );

    let mut builder = VirtualDeviceBuilder::new()?.name("virtual_tablet");
    for (axis, max) in axes {
        builder = builder
            .with_absolute_axis(&UinputAbsSetup::new(axis, AbsInfo::new(0, 0, max, 0, 0, 1)))?;
    }
    builder.with_keys(&keys)?.build()
}

fn build_keyboard(config: &Config) -> io::Result<VirtualDevice> {
    let keys = key_set(config.tablet.iter().chain(config.strip.iter()), &[]);
    VirtualDeviceBuilder::new()?
        .name("virtual_tablet")
        .with_keys(&keys)?
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_covers_the_whole_range() {
        let axis = Axis::new(0, 4096, 0, 4096, false);
        assert_eq!(axis.map(0), 0);
        assert_eq!(axis.map(4096), 4095);
        assert_eq!(axis.map(2048), 2047);
    }

    #[test]
    fn axis_maps_onto_the_right_monitor() {
        // DP-2 1680x1050+2560+84 inside a 4240x1134 desktop.
        let axis = Axis::new(0, 4096, 2560, 1680, false);
        assert_eq!(axis.map(0), 2560);
        assert_eq!(axis.map(4096), 4239);
    }

    #[test]
    fn axis_crops_the_area_and_clamps_outside_it() {
        let axis = Axis::new(1000, 3000, 0, 1000, false);
        assert_eq!(axis.map(1000), 0);
        assert_eq!(axis.map(3000), 999);
        assert_eq!(axis.map(0), 0);
        assert_eq!(axis.map(65535), 999);
    }

    #[test]
    fn axis_inverts() {
        let axis = Axis::new(0, 100, 0, 101, true);
        assert_eq!(axis.map(0), 100);
        assert_eq!(axis.map(100), 0);
    }

    #[test]
    fn pressure_is_zero_within_the_threshold() {
        assert_eq!(normalize_pressure(1740, 1740, 600, 2), 0);
        assert_eq!(normalize_pressure(1140, 1740, 600, 2), 0);
        assert_eq!(normalize_pressure(1139, 1740, 600, 2), 1202);
        assert_eq!(normalize_pressure(0, 1740, 600, 2), 3480);
    }

    #[test]
    fn pressure_never_exceeds_the_declared_maximum() {
        let config = Config::default();
        for raw in 0..=65535 {
            let value = normalize_pressure(raw, 1740, 600, 2);
            assert!(
                (0..=config.pressure_max()).contains(&value),
                "raw {raw} -> {value}"
            );
        }
    }

    #[test]
    fn any_stylus_byte_stays_in_bounds() {
        let map = Config::default().pen;
        for raw in 0..=u8::MAX {
            let combo = combo_at(&map, raw);
            assert!(combo.keys().len() <= crate::config::MAX_COMBO);
        }
    }

    #[test]
    fn a_short_report_is_not_parsed() {
        let mut report = Report::default();
        report.buffer()[TABLET_BUTTONS_HIGH] = 0xff;
        report.set_len(7);
        assert!(report.axes().is_some());
        assert!(report.pen_button().is_none());
        assert!(report.tablet_buttons().is_none());
    }

    #[test]
    fn set_len_never_exceeds_the_buffer() {
        let mut report = Report::default();
        report.set_len(usize::MAX);
        assert!(report.tablet_buttons().is_some());
    }
}
