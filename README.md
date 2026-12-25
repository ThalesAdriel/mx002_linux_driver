# MX002 Linux driver

User-space driver for the graphics tablet sold in Brazil as the Multilaser MX002,
and for rebranded versions of the same hardware.

Leia em [português](README.pt-BR.md).

## Supported devices

- Multilaser MX002
- VINSA 1060Plus
- Gotop Information Inc. [T501] Driver Inside Tablet
- 10moons G10 / 1060plus

To check whether yours is supported:

```bash
lsusb | grep 08f2:6811
```

A supported device prints something like this:

```
Bus 001 Device 005: ID 08f2:6811 Gotop Information Inc. [T501] Driver Inside Tablet
```

## Features

- Uses the full tablet area.
- All 12 physical buttons work, with configurable key combinations.
- Both stylus buttons work.
- About 700 usable pressure levels. The device is marketed as having 8192, but
  the hardware only reports 1024, and going much past 700 risks damaging the
  stylus.
- The strip printed along the edge of the tablet becomes 10 configurable
  shortcuts.
- Maps the tablet area onto a single monitor without `xinput`, so it works under
  Wayland too.

## Installation

The [releases page](https://github.com/ThalesAdriel/mx002_linux_driver/releases)
has ready-made files for x86_64 Linux with glibc 2.31 or newer. No Rust needed.

### AppImage

One file that installs, configures and removes the driver. Allow it to run and
double-click it to open the [settings page](#settings-page), which has buttons to
install and uninstall. On the terminal:

```bash
chmod +x mx002-*-x86_64.AppImage
./mx002-*-x86_64.AppImage              # opens the page
./mx002-*-x86_64.AppImage --install
```

The driver is copied to the system, so you can delete the AppImage afterwards.
Without FUSE, add `--appimage-extract-and-run`.

### Archive

```bash
tar xf mx002-*-x86_64-linux.tar.gz
cd mx002-*-x86_64-linux
./mx002 --install
```

### From source

You need [Rust](https://www.rust-lang.org/tools/install) installed.

```bash
git clone https://github.com/marvinbelfort/mx002_linux_driver.git
cd mx002_linux_driver
./install.sh
```

The script builds the project as your own user and runs `mx002 --install`.

### Install, update and uninstall

The executable manages itself, and asks for your password through `sudo` or
`pkexec`:

```bash
mx002 --install      # install, or update to this version
mx002 --uninstall    # remove, keeping the configuration and the group
mx002 --purge        # remove everything
```

Installing copies the binary to `/usr/local/bin`, adds a menu entry, creates the
`mx002` group and adds you to it, installs the udev rules, and enables a systemd
user service that starts at login. Log out and back in once so your session picks
up the `mx002` group.

### Manual installation

```bash
cargo build --release
sudo install -Dm755 target/release/mx002 /usr/local/bin/mx002
sudo install -Dm644 packaging/99-mx002.rules /etc/udev/rules.d/99-mx002.rules
sudo groupadd --system mx002 && sudo usermod -aG mx002 "$USER"
sudo modprobe uinput && sudo udevadm control --reload-rules && sudo udevadm trigger
```

Running `sudo ./mx002` works as well. In that case the driver gives up root as
soon as it has opened the USB device and `/dev/uinput`.

## Configuration

The driver reads `$XDG_CONFIG_HOME/mx002.conf`, `~/.config/mx002.conf`, or
`/etc/mx002.conf`, in that order. With none of them present it falls back to
defaults that match the original driver. A commented example lives in
[packaging/mx002.conf](packaging/mx002.conf).

```bash
mx002 --list-keys      # key names the config accepts
mx002 -c ./my.conf     # test a specific file
mx002 --no-config      # ignore config files and use the defaults
```

### Settings page

```bash
mx002 --configure
```

This opens a page, in English or Portuguese, in your browser with every setting below: record shortcuts from
the keyboard, pick a connected screen, and adjust the pen. Saving edits
`~/.config/mx002.conf` in place, keeps your comments, and restarts the service if
it is running. The page is served only on `127.0.0.1`, under a random address that
changes on every run, until you press Ctrl+C or, when opened without a terminal,
until you close the page. The page can also install and uninstall the driver,
and has a light and a dark theme: it follows the system until you pick one. The language
follows the browser, and a button at the top changes it. To edit another file, add
`--config PATH`.

### Keys

```ini
button.0  = KEY_TAB
button.7  = KEY_LEFTCTRL+KEY_KPMINUS
pen.4     = BTN_STYLUS
```

Buttons run from 0 to 13, with 10 and 11 absent from the hardware. A binding
takes up to four keys. Stylus buttons are indexed by the raw value the device
sends, which is 4 for one button and 6 for the other.

Holding a button repeats the key the way a keyboard does, rather than firing once
per tablet report as it used to. To get the old behavior back, or to stop repeats
entirely:

```ini
repeat_delay_ms = 300   # 0 repeats immediately
repeat_rate_hz  = 30    # 0 disables repeating
```

### Multiple monitors

Find your screen geometry:

```bash
xrandr | grep " connected"
```

```
HDMI-0 connected primary 2560x1080+0+0 ...
DP-2   connected 1680x1050+2560+84 ...
```

Those two screens span a desktop of 4240x1134. To confine the pen to DP-2:

```ini
desktop = 4240x1134
screen  = 1680x1050+2560+84
```

You can also use just part of the tablet surface, which lets you match the aspect
ratio of your screen so strokes keep their proportions. Crop the area in raw
units from 0 to 4096:

```ini
tablet_area = 0,500,4096,3600
```

For a rotated tablet there are `swap_axes`, `invert_x`, and `invert_y`.

The older `xinput` approach still works on X11:

```bash
xinput                                  # find the id of "virtual_tablet Pen"
xinput map-to-output 10 "DP-2"
```

### Pen sensitivity

```ini
pressure_base      = 1740   # raw value with the pen off the surface
pressure_threshold = 600    # lower is more sensitive, and more prone to false touches
pressure_scale     = 2      # stroke strength
```

The lower the threshold goes, the more likely the pen is to register contact that
was not there. Raise it far enough and touch stops working altogether, though the
cursor still tracks the pen.

### Virtual buttons

The strip printed along the edge of the tablet is not separate hardware. It is
part of the drawing surface. The driver splits a rectangle of that surface into
10 equal zones along the X axis, and touching a zone fires a shortcut instead of
drawing.

```ini
strip.enabled = true
strip.area    = 0,0,4096,300
strip.0 = KEY_LEFTCTRL+KEY_Z
strip.1 = KEY_LEFTCTRL+KEY_Y
```

Where the strip sits varies between models. To find yours, run the driver, open
`evtest` on the `virtual_tablet Pen` device, then touch the corners of the
printed strip and note the coordinates.

## Security

The driver parses bytes that come from a USB device, so it treats that input as
untrusted:

- It reads a report field only when the device actually sent enough bytes. A
  short report will not make the driver reinterpret stale buffer contents.
- No code path reachable from device data can panic. The binary is built with
  `panic = "abort"`, which would turn a panic into a denial of service.
- It clamps coordinates and pressure to the range it declared to the kernel.
- It claims only the HID interface it actually reads from.
- Under `sudo` it calls `prctl(NO_NEW_PRIVS)` and drops privileges irreversibly
  once the devices are open.
- Running as root, it rejects config files that root does not own, or that group
  or others can write to.
- Config files have a size limit, and the driver
  validates key names against the evdev table.
- The udev rules grant `/dev/uinput` to the `mx002` group rather than to every
  logged-in user. Anyone in that group can inject input events.

## Protocol probe

```bash
mx002 --probe
```

This sweeps the HID SET REPORT combinations and prints the pressure range seen
for each one, which shows whether any of them unlocks the advertised 8192 levels.
Keep the pen pressed and moving during the run, which takes about a minute. If
the tablet stops responding afterward, unplug it and plug it back in.

## Roadmap

- [x] Direct configuration of the emitted key combinations.
- [x] Mapping the tablet area against multiple monitors.
- [x] Support for the 10 virtual buttons.
- [ ] Exhaust the SET REPORT combinations to determine whether any of them
      enables the advertised pressure of 8192. The tool is written (`--probe`),
      but it still has to be run against the hardware. The suspicion remains that
      1024 is all there is.

## Development

```bash
cargo test
cargo clippy --all-targets
tests/ui.py            # settings page in a headless Firefox
```

`tests/driver.rs` runs the real binary against a fake libusb and uinput
(`tests/shim.c`), so it needs a C compiler but no tablet. To compare two builds
report by report, or to profile them over 1000 rounds:

```bash
MX002_BASELINE=/path/to/old/mx002 cargo test --release
MX002_BASELINE=/path/to/old/mx002 cargo test --release --test driver -- --ignored --nocapture
```

CI runs all of this, plus an install and uninstall of the archive and the AppImage, on every
push and pull request. To publish a release, change the version in `Cargo.toml`,
commit, and push a matching tag such as `v1.2.3`.

## References

- [Tool that enables expanded mode for the tablet, by DigiMend](https://github.com/DIGImend/10moons-tools)
- [Learning about the possibility of creating user-space drivers](https://github.com/alex-s-v/10moons-driver)

This code is a combination of the two above, with some improvements.
