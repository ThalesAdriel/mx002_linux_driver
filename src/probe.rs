use std::time::{Duration, Instant};

use crate::physical_device::{PhysicalDevice, REPORT_BYTES};

const SAMPLE_WINDOW: Duration = Duration::from_millis(300);
const READ_TIMEOUT: Duration = Duration::from_millis(60);

/// Sweep the SET REPORT combinations looking for one that widens the pressure
/// range beyond the ~1024 levels of the known full mode.
pub fn run(device: &PhysicalDevice) -> Result<(), String> {
    println!("SET REPORT probe. Keep the pen pressed and moving during the test.");
    println!("Takes about a minute. If the tablet stops responding, replug the cable.\n");

    let (mut best_span, mut best_label, mut accepted) = (0, String::from("none"), 0);
    let modes = (0x02..=0x0f)
        .flat_map(|id| (0..=2).flat_map(move |index| (1..=4).map(move |mode| (id, index, mode))));
    for (id, index, mode) in modes {
        if device.set_mode(id, index, mode).is_err() {
            continue;
        }
        accepted += 1;

        let pressures = sample(device);
        let (Some(min), Some(max)) = (pressures.iter().min(), pressures.iter().max()) else {
            continue;
        };
        let (span, samples) = (max - min, pressures.len());
        let label = format!("wValue=0x03{id:02x} wIndex={index} payload[1]=0x{mode:02x}");
        println!("{label}: pressure {min}..{max}, span {span} ({samples} samples)");
        if span > best_span {
            (best_span, best_label) = (span, label);
        }
    }

    println!("\n{accepted} combinations accepted by the device.");
    println!("Widest pressure span: {best_span} with {best_label}.");
    if best_span <= 1024 {
        println!("Nothing above the 1024 levels of full mode: the advertised 8192 are marketing.");
    }
    device.set_full_mode()
}

fn sample(device: &PhysicalDevice) -> Vec<u16> {
    let mut buffer = [0u8; REPORT_BYTES];
    let mut pressures = Vec::new();
    let deadline = Instant::now() + SAMPLE_WINDOW;
    while Instant::now() < deadline {
        if let Ok([_, _, _, _, _, high, low, ..]) = device.read(&mut buffer, READ_TIMEOUT) {
            pressures.push(u16::from_be_bytes([*high, *low]));
        }
    }
    pressures
}
