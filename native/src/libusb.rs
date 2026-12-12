use crate::windows::SystemLibrary;
use std::ffi::{CStr, c_char, c_int, c_void};

const DISPLAY_USB_ID: [u8; 4] = [0x5f, 0x34, 0x32, 0x91];
const VIDEO_INTERFACE: c_int = 3;
const VIDEO_ENDPOINT: c_int = 0x04;
const TIMEOUT_MS: c_int = 1000;
const CHUNK_SIZE: usize = 64 * 1024;

// The Windows libusb-0.1 ABI packs these structures. Only the prefixes we
// read are represented here. libusb owns the linked lists.
#[repr(C, packed)]
struct UsbBus {
    next: *mut UsbBus,
    prev: *mut UsbBus,
    dirname: [u8; 512],
    devices: *mut UsbEntry,
}

#[repr(C, packed)]
struct UsbEntry {
    next: *mut UsbEntry,
    prev: *mut UsbEntry,
    filename: [u8; 512],
    bus: *mut UsbBus,
    descriptor: [u8; 18],
}

type Handle = *mut c_void;
type BulkWrite = unsafe extern "C" fn(Handle, c_int, *mut u8, c_int, c_int) -> c_int;
type ControlMessage =
    unsafe extern "C" fn(Handle, c_int, c_int, c_int, c_int, *mut u8, c_int, c_int) -> c_int;
type Interface = unsafe extern "C" fn(Handle, c_int) -> c_int;

pub struct Usb {
    _library: SystemLibrary,
    find_busses: unsafe extern "C" fn() -> c_int,
    find_devices: unsafe extern "C" fn() -> c_int,
    get_busses: unsafe extern "C" fn() -> *mut UsbBus,
    open: unsafe extern "C" fn(*mut UsbEntry) -> Handle,
    close: unsafe extern "C" fn(Handle) -> c_int,
    claim_interface: Interface,
    release_interface: Interface,
    control_message: ControlMessage,
    bulk_write: BulkWrite,
    strerror: unsafe extern "C" fn() -> *const c_char,
}

impl Usb {
    pub fn load() -> Result<Self, String> {
        let library = SystemLibrary::load("libusb0.dll")?;
        macro_rules! symbol {
            ($name:literal, $abi:ty) => {{
                let address = library.symbol($name)?;
                // Each destination type follows the libusb-win32 declaration.
                unsafe { std::mem::transmute::<*const c_void, $abi>(address) }
            }};
        }
        let init = symbol!(c"usb_init", unsafe extern "C" fn());
        let usb = Self {
            find_busses: symbol!(c"usb_find_busses", unsafe extern "C" fn() -> c_int),
            find_devices: symbol!(c"usb_find_devices", unsafe extern "C" fn() -> c_int),
            get_busses: symbol!(c"usb_get_busses", unsafe extern "C" fn() -> *mut UsbBus),
            open: symbol!(c"usb_open", unsafe extern "C" fn(*mut UsbEntry) -> Handle),
            close: symbol!(c"usb_close", unsafe extern "C" fn(Handle) -> c_int),
            claim_interface: symbol!(c"usb_claim_interface", Interface),
            release_interface: symbol!(c"usb_release_interface", Interface),
            control_message: symbol!(c"usb_control_msg", ControlMessage),
            bulk_write: symbol!(c"usb_bulk_write", BulkWrite),
            strerror: symbol!(c"usb_strerror", unsafe extern "C" fn() -> *const c_char),
            _library: library,
        };
        unsafe { init() };
        Ok(usb)
    }

    pub fn scan(&mut self) -> Result<Vec<DeviceRef<'_>>, String> {
        self.check(unsafe { (self.find_busses)() }, "usb_find_busses")?;
        self.check(unsafe { (self.find_devices)() }, "usb_find_devices")?;

        let mut devices = Vec::new();
        let mut bus = unsafe { (self.get_busses)() };
        // No handles outlive the enumeration borrow or a subsequent rescan.
        while let Some(current_bus) = unsafe { bus.as_ref() } {
            let mut device = current_bus.devices;
            while let Some(entry) = unsafe { device.as_ref() } {
                if entry.descriptor[8..12] == DISPLAY_USB_ID {
                    let end = entry
                        .filename
                        .iter()
                        .position(|&byte| byte == 0)
                        .unwrap_or(512);
                    devices.push(DeviceRef {
                        usb: self,
                        raw: device,
                        path: String::from_utf8_lossy(&entry.filename[..end]).into_owned(),
                    });
                }
                device = entry.next;
            }
            bus = current_bus.next;
        }
        devices.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(devices)
    }

    fn check(&self, result: c_int, operation: &str) -> Result<c_int, String> {
        if result < 0 {
            let message = unsafe { (self.strerror)() };
            let detail = match message.is_null() {
                true => String::new(),
                false => unsafe { CStr::from_ptr(message) }
                    .to_string_lossy()
                    .into_owned(),
            };
            return Err(format!("{operation} failed ({result}): {detail}"));
        }
        Ok(result)
    }
}

pub struct DeviceRef<'usb> {
    usb: &'usb Usb,
    raw: *mut UsbEntry,
    pub path: String,
}

impl<'usb> DeviceRef<'usb> {
    pub fn open(self) -> Result<Device<'usb>, String> {
        let handle = unsafe { (self.usb.open)(self.raw) };
        if handle.is_null() {
            return Err(format!("usb_open failed for {}", self.path));
        }
        let mut device = Device {
            usb: self.usb,
            handle,
            path: self.path,
            claimed: false,
        };
        device.check(
            unsafe { (device.usb.claim_interface)(handle, VIDEO_INTERFACE) },
            "claim MI_03",
        )?;
        device.claimed = true;
        Ok(device)
    }
}

pub struct Device<'usb> {
    usb: &'usb Usb,
    handle: Handle,
    pub path: String,
    claimed: bool,
}

impl Device<'_> {
    fn check(&self, result: c_int, operation: &str) -> Result<c_int, String> {
        self.usb
            .check(result, operation)
            .map_err(|error| format!("{}: {error}", self.path))
    }

    pub fn report(&self, command: &[u8], read_reply: bool) -> Result<[u8; 8], String> {
        let mut payload = [0; 8];
        payload[..command.len()].copy_from_slice(command);
        // Feature reports address MI_00 over the default control pipe of
        // the same device that owns MI_03. This keeps the two screens paired.
        let sent = self.control(0x21, 0x09, &mut payload, "SET_REPORT");
        let sent = sent.map_err(|error| format!("{error} for {command:02X?}"))?;
        if sent != 8 {
            return Err(format!(
                "{}: short SET_REPORT for {command:02X?}: {sent}/8",
                self.path
            ));
        }
        let mut reply = [0; 8];
        if read_reply {
            let received = self.control(0xa1, 0x01, &mut reply, "GET_REPORT");
            let received = received.map_err(|error| format!("{error} for {command:02X?}"))?;
            if received != 8 {
                return Err(format!(
                    "{}: short GET_REPORT for {command:02X?}: {received}/8",
                    self.path
                ));
            }
        }
        Ok(reply)
    }

    fn control(
        &self,
        request_type: c_int,
        request: c_int,
        payload: &mut [u8; 8],
        name: &str,
    ) -> Result<c_int, String> {
        const FEATURE_REPORT_ID_ZERO: c_int = 0x0300;
        let result = unsafe {
            (self.usb.control_message)(
                self.handle,
                request_type,
                request,
                FEATURE_REPORT_ID_ZERO,
                0,
                payload.as_mut_ptr(),
                8,
                TIMEOUT_MS,
            )
        };
        self.check(result, name)
    }

    pub fn write_frame(&self, frame: &mut [u8]) -> Result<(), String> {
        transfer(frame, |chunk| self.bulk_write(chunk))
    }
    fn bulk_write(&self, bytes: &mut [u8]) -> Result<(), String> {
        let length = bytes.len() as c_int;
        let result = unsafe {
            (self.usb.bulk_write)(
                self.handle,
                VIDEO_ENDPOINT,
                bytes.as_mut_ptr(),
                length,
                TIMEOUT_MS,
            )
        };
        let sent = self.check(result, "bulk OUT 0x04")?;
        if sent != length {
            return Err(format!(
                "{}: short bulk OUT write: {sent}/{length} bytes",
                self.path
            ));
        }
        Ok(())
    }
}

impl Drop for Device<'_> {
    fn drop(&mut self) {
        if self.claimed {
            unsafe { (self.usb.release_interface)(self.handle, VIDEO_INTERFACE) };
        }
        unsafe { (self.usb.close)(self.handle) };
    }
}

fn transfer(
    frame: &mut [u8],
    mut send: impl FnMut(&mut [u8]) -> Result<(), String>,
) -> Result<(), String> {
    for (index, chunk) in frame.chunks_mut(CHUNK_SIZE).enumerate() {
        send(chunk).map_err(|error| format!("frame chunk {}: {error}", index + 1))?;
    }
    send(&mut []).map_err(|error| format!("frame terminator: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bulk_ends_with_zlp_and_aborts_on_failure() {
        let mut frame = vec![0; 153616];
        let mut chunks = Vec::new();
        transfer(&mut frame, |c| {
            chunks.push(c.len());
            Ok(())
        })
        .unwrap();
        assert_eq!(chunks, [65536, 65536, 22544, 0]);
        for failure in ["short write", "timeout"] {
            let mut calls = 0;
            let err = transfer(&mut frame, |_| {
                calls += 1;
                if calls == 2 {
                    Err(failure.into())
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert_eq!(calls, 2);
            assert!(err.contains(failure));
        }
    }
}
