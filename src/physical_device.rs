use std::time::Duration;

use rusb::{
    ConfigDescriptor, Context, Device, DeviceHandle, Direction, Error as RusbError, TransferType,
    UsbContext,
};

pub const REPORT_BYTES: usize = 64;
const FULL_MODE_REPORT: [u8; 8] = [0x08, 0x03, 0x00, 0xff, 0xf0, 0x00, 0xff, 0xf0];
const CONTROL_TIMEOUT: Duration = Duration::from_millis(250);
const READ_TIMEOUT: Duration = Duration::from_secs(1);

pub struct PhysicalDevice {
    handle: DeviceHandle<Context>,
    endpoint: u8,
}

impl PhysicalDevice {
    pub fn open(vid: u16, pid: u16) -> Result<Self, String> {
        let context = Context::new().map_err(|e| format!("starting libusb: {e}"))?;
        let device = find_device(&context, vid, pid)?;
        let mut handle = device
            .open()
            .map_err(|e| format!("opening the device: {e} (permissions? see the README)"))?;

        handle
            .set_auto_detach_kernel_driver(true)
            .map_err(|e| format!("detaching the kernel driver: {e}"))?;

        let configs = configurations(&device);
        let (interface, endpoint) =
            interrupt_endpoint(&configs).ok_or("no 64-byte HID interrupt endpoint found")?;

        handle
            .claim_interface(interface)
            .map_err(|e| format!("claiming interface {interface}: {e}"))?;
        handle
            .reset()
            .map_err(|e| format!("resetting the device: {e}"))?;

        Ok(PhysicalDevice { handle, endpoint })
    }

    pub fn set_full_mode(&self) -> Result<(), String> {
        self.set_report(0x0308, 2, &FULL_MODE_REPORT)
            .map_err(|e| format!("enabling full mode: {e}"))
    }

    pub fn set_report(&self, value: u16, index: u16, report: &[u8]) -> Result<(), RusbError> {
        self.handle
            .write_control(0x21, 0x09, value, index, report, CONTROL_TIMEOUT)
            .map(|_| ())
    }

    pub fn read(&self, buffer: &mut [u8; REPORT_BYTES]) -> Result<usize, RusbError> {
        self.handle
            .read_interrupt(self.endpoint, buffer, READ_TIMEOUT)
    }

    pub fn read_with_timeout(
        &self,
        buffer: &mut [u8; REPORT_BYTES],
        timeout: Duration,
    ) -> Result<usize, RusbError> {
        self.handle.read_interrupt(self.endpoint, buffer, timeout)
    }
}

fn find_device(context: &Context, vid: u16, pid: u16) -> Result<Device<Context>, String> {
    context
        .devices()
        .map_err(|e| format!("listing USB devices: {e}"))?
        .iter()
        .find(|device| match device.device_descriptor() {
            Ok(d) => d.vendor_id() == vid && d.product_id() == pid,
            Err(_) => false,
        })
        .ok_or_else(|| format!("device {vid:04x}:{pid:04x} not found"))
}

fn configurations(device: &Device<Context>) -> Vec<ConfigDescriptor> {
    let count = match device.device_descriptor() {
        Ok(descriptor) => descriptor.num_configurations(),
        Err(_) => return Vec::new(),
    };
    (0..count)
        .filter_map(|n| device.config_descriptor(n).ok())
        .collect()
}

/// Claim only the interface that actually carries the tablet reports.
fn interrupt_endpoint(configs: &[ConfigDescriptor]) -> Option<(u8, u8)> {
    configs
        .iter()
        .flat_map(|config| config.interfaces())
        .flat_map(|interface| interface.descriptors())
        .filter(|descriptor| descriptor.class_code() == rusb::constants::LIBUSB_CLASS_HID)
        .find_map(|descriptor| {
            descriptor
                .endpoint_descriptors()
                .find(|endpoint| {
                    endpoint.direction() == Direction::In
                        && endpoint.transfer_type() == TransferType::Interrupt
                        && endpoint.max_packet_size() as usize == REPORT_BYTES
                })
                .map(|endpoint| (descriptor.interface_number(), endpoint.address()))
        })
}
