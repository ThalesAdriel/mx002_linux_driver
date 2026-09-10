use std::time::{Duration, Instant};

use crate::physical_device::{PhysicalDevice, REPORT_BYTES};

const SAMPLE_WINDOW: Duration = Duration::from_millis(300);
const READ_TIMEOUT: Duration = Duration::from_millis(60);
const PRESSURE_HIGH: usize = 5;
const PRESSURE_LOW: usize = 6;

/// Sweep the SET REPORT combinations looking for one that widens the pressure
/// range beyond the ~1024 levels of the known full mode.
pub fn run(device: &PhysicalDevice) -> Result<(), String> {
    println!("SET REPORT probe. Keep the pen pressed and moving during the test.");
    println!("Takes about a minute. If the tablet stops responding, replug the cable.\n");

    let mut best_span = 0;
    let mut best_label = String::from("none");
    let mut accepted = 0;

    for id in 0x02u8..=0x0f {
        for index in [0u16, 1, 2] {
            for mode in [0x01u8, 0x02, 0x03, 0x04] {
                let value = 0x0300 | u16::from(id);
                let payload = [id, mode, 0x00, 0xff, 0xf0, 0x00, 0xff, 0xf0];
                if device.set_report(value, index, &payload).is_err() {
                    continue;
                }
                accepted += 1;

                let (min, max, samples) = sample(device);
                if samples == 0 {
                    continue;
                }
                let span = max - min;
                let label = format!("wValue=0x{value:04x} wIndex={index} payload[1]=0x{mode:02x}");
                println!("{label}: pressure {min}..{max}, span {span} ({samples} samples)");
                if span > best_span {
                    best_span = span;
                    best_label = label;
                }
            }
        }
    }

    println!("\n{accepted} combinations accepted by the device.");
    println!("Widest pressure span: {best_span} with {best_label}.");
    if best_span <= 1024 {
        println!("Nothing above the 1024 levels of full mode: the advertised 8192 are marketing.");
    }

    device.set_full_mode()
}

fn sample(device: &PhysicalDevice) -> (i32, i32, u32) {
    let mut buffer = [0u8; REPORT_BYTES];
    let (mut min, mut max, mut samples) = (i32::MAX, i32::MIN, 0);
    let deadline = Instant::now() + SAMPLE_WINDOW;

    while Instant::now() < deadline {
        let read = device.read_with_timeout(&mut buffer, READ_TIMEOUT);
        if !matches!(read, Ok(len) if len > PRESSURE_LOW) {
            continue;
        }
        let pressure = i32::from(buffer[PRESSURE_HIGH]) << 8 | i32::from(buffer[PRESSURE_LOW]);
        min = min.min(pressure);
        max = max.max(pressure);
        samples += 1;
    }

    if samples == 0 {
        (0, 0, 0)
    } else {
        (min, max, samples)
    }
}
