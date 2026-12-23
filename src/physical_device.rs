use std::time::Duration;

use rusb::{
    Context, Device, DeviceHandle, Direction, Error as RusbError, TransferType, UsbContext,
};

const VID: u16 = 0x08f2;
const PID: u16 = 0x6811;
pub const REPORT_BYTES: usize = 64;
const CONTROL_TIMEOUT: Duration = Duration::from_millis(250);

pub struct PhysicalDevice {
    handle: DeviceHandle<Context>,
    endpoint: u8,
}

impl PhysicalDevice {
    pub fn open() -> Result<Self, String> {
        let context = Context::new().map_err(fail("starting libusb"))?;
        let device = context
            .devices()
            .map_err(fail("listing USB devices"))?
            .iter()
            .find(|device| {
                device
                    .device_descriptor()
                    .is_ok_and(|d| (d.vendor_id(), d.product_id()) == (VID, PID))
            })
            .ok_or_else(|| format!("device {VID:04x}:{PID:04x} not found"))?;
        let mut handle = device
            .open()
            .map_err(|e| format!("opening the device: {e} (permissions? see the README)"))?;
        handle
            .set_auto_detach_kernel_driver(true)
            .map_err(fail("detaching the kernel driver"))?;

        let (interface, endpoint) =
            interrupt_endpoint(&device).ok_or("no 64-byte HID interrupt endpoint found")?;
        handle
            .claim_interface(interface)
            .map_err(fail(&format!("claiming interface {interface}")))?;
        handle.reset().map_err(fail("resetting the device"))?;

        Ok(PhysicalDevice { handle, endpoint })
    }

    pub fn set_full_mode(&self) -> Result<(), String> {
        self.set_mode(0x08, 2, 0x03)
            .map(drop)
            .map_err(fail("enabling full mode"))
    }

    /// HID SET REPORT of a feature report.
    pub fn set_mode(&self, id: u8, index: u16, mode: u8) -> Result<usize, RusbError> {
        let value = 0x0300 | u16::from(id);
        let report = [id, mode, 0x00, 0xff, 0xf0, 0x00, 0xff, 0xf0];
        self.handle
            .write_control(0x21, 0x09, value, index, &report, CONTROL_TIMEOUT)
    }

    pub fn read<'a>(
        &self,
        buffer: &'a mut [u8; REPORT_BYTES],
        timeout: Duration,
    ) -> Result<&'a [u8], RusbError> {
        let len = self.handle.read_interrupt(self.endpoint, buffer, timeout)?;
        Ok(buffer.get(..len).unwrap_or(buffer))
    }
}

/// Say which step an error comes from.
fn fail(step: &str) -> impl Fn(RusbError) -> String + '_ {
    move |e| format!("{step}: {e}")
}

/// Claim only the interface that actually carries the tablet reports.
fn interrupt_endpoint(device: &Device<Context>) -> Option<(u8, u8)> {
    let count = device.device_descriptor().ok()?.num_configurations();
    (0..count)
        .filter_map(|n| device.config_descriptor(n).ok())
        .find_map(|config| {
            config
                .interfaces()
                .flat_map(|interface| interface.descriptors())
                .filter(|d| d.class_code() == rusb::constants::LIBUSB_CLASS_HID)
                .flat_map(|d| {
                    d.endpoint_descriptors()
                        .map(move |e| (d.interface_number(), e))
                })
                .find(|(_, endpoint)| {
                    endpoint.direction() == Direction::In
                        && endpoint.transfer_type() == TransferType::Interrupt
                        && endpoint.max_packet_size() as usize == REPORT_BYTES
                })
                .map(|(interface, endpoint)| (interface, endpoint.address()))
        })
}
