//! Runs the real binary against `shim.c` and checks every byte it would send to
//! the kernel. GOLDEN was recorded with the driver as of commit 32ed73f.
//!
//! MX002_BASELINE=/path/to/another/mx002 also compares both binaries report by
//! report, over far more input.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::{env, fs};

const NEW: &str = env!("CARGO_BIN_EXE_mx002");
const TMP: &str = env!("CARGO_TARGET_TMPDIR");
const REPORTS: usize = 4000;
const GOLDEN_SEEDS: u64 = 3;

const CONFIGS: [(&str, &str); 7] = [
    ("defaults", ""),
    (
        "monitor",
        "desktop = 4240x1134\nscreen = 1680x1050+2560+84\ntablet_area = 100,500,4000,3600",
    ),
    (
        "rotated",
        "swap_axes = yes\ninvert_x = on\ninvert_y = 1\ntablet_area = 7,11,3001,4093\ndesktop = 65535x65535\nscreen = 65535x65535",
    ),
    (
        "strip",
        "strip.enabled = true\nstrip.area = 0,0,4096,1500\nstrip.0 = KEY_LEFTCTRL+KEY_Z\nstrip.3 = KEY_A\nstrip.4 = KEY_A+KEY_B\nstrip.9 = KEY_DELETE",
    ),
    (
        "combos",
        "pen.4 = BTN_STYLUS+BTN_LEFT\npen.6 = BTN_LEFT+BTN_RIGHT\npen.0 = BTN_STYLUS2\npen.15 = KEY_F1\nbutton.0 =\nbutton.1 = KEY_A+KEY_B+KEY_C+KEY_D\nbutton.10 = KEY_X\nrepeat_rate_hz = 0",
    ),
    ("fast repeat", "repeat_delay_ms = 0\nrepeat_rate_hz = 250"),
    (
        "pressure",
        "pressure_base = 65535\npressure_threshold = 0\npressure_scale = 64",
    ),
];

const GOLDEN: [[u64; GOLDEN_SEEDS as usize]; CONFIGS.len()] = [
    [
        0x8919_5038_14a9_2894,
        0x5661_8ecc_1d18_f533,
        0x6e1d_a1f5_16d2_bcae,
    ],
    [
        0x7b30_d1a2_d5ad_8c02,
        0xb778_af04_0fee_99bb,
        0x6865_86d9_b0cc_36f4,
    ],
    [
        0xac1c_af63_a476_1603,
        0x9cd6_64f1_46e8_e9e5,
        0x8573_f4a0_1231_1501,
    ],
    [
        0xa11c_ffe4_f794_6782,
        0xe4c7_e28a_e85a_d066,
        0x95a3_7f3d_b77c_9d4f,
    ],
    [
        0x71c3_609f_80ad_d5ea,
        0xc2f5_3799_4134_9ba2,
        0x1e39_bf92_e45e_846f,
    ],
    [
        0x348d_0db2_b42c_2798,
        0x992e_53e9_3ae2_9d5b,
        0x127e_5399_d309_f644,
    ],
    [
        0x8443_bb2e_8287_2ba4,
        0x9625_1ef5_856a_ed1d,
        0x707e_2c66_1174_3508,
    ],
];

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) as u32) % limit
    }
}

struct Record {
    dt_us: u32,
    result: i32,
    fail_writes: bool,
    data: [u8; 64],
}

fn shim() -> &'static Path {
    static SHIM: OnceLock<PathBuf> = OnceLock::new();
    SHIM.get_or_init(|| {
        let library = Path::new(TMP).join("shim.so");
        let status = Command::new("cc")
            .args(["-O2", "-w", "-shared", "-fPIC", "-o"])
            .arg(&library)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shim.c"))
            .status()
            .expect("a C compiler is needed to build the shim");
        assert!(status.success());
        library
    })
}

/// Strokes, held buttons, short reports, USB errors and failed writes. Odd
/// seeds also send reports made of pure noise.
fn session(seed: u64, reports: usize) -> Vec<Record> {
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let (mut x, mut y, mut pressure) = (2000i32, 2000i32, 1740i32);
    let (mut buttons, mut pen) = (0xffffu16, 0u8);
    let mut step = |i: usize| {
        let mut data = [0u8; 64];
        if random.below(4) > 0 {
            x = (x + random.below(201) as i32 - 100).clamp(0, 4200);
            y = (y + random.below(201) as i32 - 100).clamp(0, 4200);
        }
        match random.below(40) {
            0 => pressure = 1740 - random.below(1741) as i32,
            1 => pressure = 1740,
            2 | 3 => buttons ^= 1 << random.below(16),
            4 => buttons = 0xffff,
            5 => pen = [0, 4, 6, 15, 16, 255][random.below(6) as usize],
            _ => {}
        }
        data[1..3].copy_from_slice(&(x as u16).to_be_bytes());
        data[3..5].copy_from_slice(&(y as u16).to_be_bytes());
        data[5..7].copy_from_slice(&(pressure as u16).to_be_bytes());
        data[9] = pen;
        data[11..13].copy_from_slice(&buttons.to_le_bytes());
        if seed % 2 == 1 && i.is_multiple_of(16) {
            data.fill_with(|| random.below(256) as u8);
        }
        Record {
            dt_us: [1000, 5000, 5000, 40_000, 400_000][random.below(5) as usize],
            result: match random.below(50) {
                0 => random.below(14) as i32,
                1 => -7,  // timeout
                2 => -9,  // pipe
                3 => -10, // interrupted
                _ => 64,
            },
            fail_writes: random.below(60) == 0,
            data,
        }
    };
    (0..reports).map(&mut step).collect()
}

fn encode(records: &[Record]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(records.len() * 76);
    for r in records {
        bytes.extend(r.dt_us.to_ne_bytes());
        bytes.extend(r.result.to_ne_bytes());
        bytes.extend(i32::from(r.fail_writes).to_ne_bytes());
        bytes.extend(r.data);
    }
    bytes
}

/// A directory of its own for each run, since tests share the process.
fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(TMP).join(name.replace(' ', "-"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn drive(binary: &str, name: &str, config: &str, records: &[Record]) -> (String, Output) {
    drive_with(binary, name, config, records, &[])
}

fn drive_with(
    binary: &str,
    name: &str,
    config: &str,
    records: &[Record],
    extra: &[&str],
) -> (String, Output) {
    let dir = workdir(name);
    fs::write(dir.join("mx002.conf"), config).unwrap();
    fs::write(dir.join("input"), encode(records)).unwrap();
    let output = Command::new(binary)
        .args(["--config", "mx002.conf"])
        .args(extra)
        .current_dir(&dir)
        .env("LD_PRELOAD", shim())
        .env("SHIM_IN", "input")
        .env("SHIM_TRACE", "trace")
        .output()
        .unwrap();
    (fs::read_to_string(dir.join("trace")).unwrap(), output)
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Events the shim saw after the devices were created, as "device type code value".
fn events(records: &[Record], name: &str, config: &str) -> Vec<String> {
    let (trace, output) = drive(NEW, name, config, records);
    assert!(output.status.success(), "{}", stderr(&output));
    trace
        .lines()
        .filter_map(|line| line.strip_prefix("event "))
        .map(String::from)
        .collect()
}

fn report(x: u16, y: u16, pressure: u16, pen: u8, buttons: u16) -> Record {
    let mut data = [0u8; 64];
    data[1..3].copy_from_slice(&x.to_be_bytes());
    data[3..5].copy_from_slice(&y.to_be_bytes());
    data[5..7].copy_from_slice(&pressure.to_be_bytes());
    data[9] = pen;
    data[11..13].copy_from_slice(&buttons.to_le_bytes());
    Record {
        dt_us: 5000,
        result: 64,
        fail_writes: false,
        data,
    }
}

#[test]
fn output_matches_the_recorded_driver() {
    // The baseline, when given, has to agree with the table as well.
    for binary in env::var("MX002_BASELINE").into_iter().chain([NEW.into()]) {
        let mut actual = GOLDEN;
        for (c, (name, config)) in CONFIGS.iter().enumerate() {
            for seed in 0..GOLDEN_SEEDS {
                let (trace, output) = drive(&binary, name, config, &session(seed, REPORTS));
                assert!(output.status.success(), "{name}: {}", stderr(&output));
                assert!(trace.lines().filter(|l| l.starts_with("event")).count() > REPORTS);
                actual[c][seed as usize] = fnv(&trace);
            }
        }
        assert!(actual == GOLDEN, "{binary} differs: {actual:#x?}");
    }
}

#[test]
fn output_matches_the_baseline_binary() {
    let Ok(baseline) = env::var("MX002_BASELINE") else {
        eprintln!("skipped: MX002_BASELINE is not set");
        return;
    };
    for (name, config) in CONFIGS {
        for seed in 100..150 {
            let input = session(seed, REPORTS);
            let (old, old_output) = drive(&baseline, "baseline", config, &input);
            let (new, new_output) = drive(NEW, "candidate", config, &input);
            for (n, (a, b)) in old.lines().zip(new.lines()).enumerate() {
                assert_eq!(a, b, "{name}, seed {seed}, trace line {n}");
            }
            assert_eq!(old.len(), new.len(), "{name}, seed {seed}");
            assert_eq!(old_output, new_output, "{name}, seed {seed}");
        }
    }
}

#[test]
fn the_probe_sweeps_every_combination() {
    // 168 combinations sample for 300 ms each; leave some without any report.
    let records: Vec<_> = (0..2000u32)
        .map(|i| Record {
            dt_us: 50_000,
            result: if i / 9 % 3 == 0 { -7 } else { 64 },
            ..report(0, 0, (i * 37 % 1741) as u16, 0, 0xffff)
        })
        .collect();
    let (trace, output) = drive_with(NEW, "probe", "", &records, &["--probe"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    assert_eq!(trace.matches("control 21 09").count(), 1 + 168 + 1);
    assert!(text.contains("\n168 combinations accepted by the device.\n"));
    assert!(text.contains("wValue=0x0302 wIndex=0 payload[1]=0x03: pressure "));
    if let Ok(baseline) = env::var("MX002_BASELINE") {
        let old = drive_with(&baseline, "old probe", "", &records, &["--probe"]);
        assert_eq!(old, (trace, output));
    }
}

#[test]
fn a_stroke_reaches_the_kernel() {
    let stroke = [
        report(0, 0, 1740, 0, 0xffff),
        report(2048, 4096, 1000, 0, 0xffff),
        report(2048, 4096, 1740, 4, 0xfffe),
    ];
    assert_eq!(
        events(&stroke, "stroke", ""),
        [
            "0 3 0 0",
            "0 3 1 0",
            "0 3 24 0",
            "0 0 0 0",
            "0 3 0 2047",
            "0 3 1 4095",
            "0 3 24 1480",
            "0 1 330 1",
            "0 0 0 0",
            "1 1 15 1",
            "1 0 0 0",
            "0 1 331 1",
            "0 3 24 0",
            "0 1 330 0",
            "0 0 0 0",
        ]
    );
}

#[test]
fn a_failed_write_is_retried_with_the_next_report() {
    let mut lost = report(100, 100, 1740, 0, 0xfffe);
    lost.fail_writes = true;
    let same = report(100, 100, 1740, 0, 0xfffe);
    let seen = events(&[lost, same], "retry", "repeat_rate_hz = 0");
    assert_eq!(seen[..2], ["1 1 15 1", "1 0 0 0"]);
    assert_eq!(seen.len(), 6);
}

#[test]
fn a_broken_device_stops_the_driver() {
    let mut unplugged = report(0, 0, 0, 0, 0);
    unplugged.result = -4;
    let (_, output) = drive(NEW, "unplugged", "", &[unplugged]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "mx002: device disconnected\n");

    let broken: Vec<_> = (0..64)
        .map(|_| Record {
            result: -9,
            ..report(0, 0, 0, 0, 0)
        })
        .collect();
    let (_, output) = drive(NEW, "broken", "", &broken);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "mx002: reading from the device: Pipe error\nmx002: 64 consecutive errors, giving up\n"
    );
    let (_, output) = drive(NEW, "recovers", "", &broken[1..]);
    assert!(output.status.success());
}

/// cargo test --release -- --ignored --nocapture profile
#[test]
#[ignore = "takes a while; prints timings"]
fn profile() {
    let still = || (0..1000).map(|_| report(9, 9, 1740, 0, 0xffff)).collect();
    let stroke = (0..1000u16)
        .map(|i| report(i * 4, i * 3, 900 - i % 400, 0, 0xffff))
        .collect();
    let held = (0..1000).map(|_| report(9, 9, 1740, 0, 0xfffe)).collect();
    let scenarios: [(&str, Vec<Record>); 4] = [
        ("still", still()),
        ("stroke", stroke),
        ("held button", held),
        ("mixed", session(2, 1000)),
    ];
    let binaries = env::var("MX002_BASELINE").into_iter().chain([NEW.into()]);
    for binary in binaries {
        println!("{binary}");
        for (name, records) in &scenarios {
            let dir = workdir("profile");
            fs::write(dir.join("input"), encode(records)).unwrap();
            let output = Command::new(&binary)
                .arg("--no-config")
                .current_dir(&dir)
                .env("LD_PRELOAD", shim())
                .env("SHIM_IN", "input")
                .env("SHIM_PROFILE", "1000")
                .output()
                .unwrap();
            let text = stderr(&output);
            let line = text.lines().find(|l| l.starts_with("profile")).unwrap();
            println!("  {name:12} {line}");
        }
    }
}
