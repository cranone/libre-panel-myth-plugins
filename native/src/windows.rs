use std::ffi::{c_char, c_void};
use std::io;
use std::mem::size_of;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
}

pub struct SystemLibrary(*mut c_void);

impl SystemLibrary {
    pub fn load(name: &str) -> Result<Self, String> {
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0800;
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let handle =
            unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if handle.is_null() {
            return Err(format!(
                "could not load {name} from System32: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(Self(handle))
    }

    pub fn symbol(&self, name: &std::ffi::CStr) -> Result<*const c_void, String> {
        let address = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        if address.is_null() {
            return Err(format!("libusb0.dll is missing {}", name.to_string_lossy()));
        }
        Ok(address)
    }
}

impl Drop for SystemLibrary {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    default_heap_id: usize,
    module_id: u32,
    thread_count: u32,
    parent_pid: u32,
    base_priority: i32,
    flags: u32,
    name: [u16; 260],
}

pub fn mythcool_processes() -> Result<Vec<u32>, String> {
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const ERROR_NO_MORE_FILES: i32 = 18;
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot as isize == -1 {
        return Err(format!(
            "could not check whether Myth.Cool is running: {}",
            io::Error::last_os_error()
        ));
    }
    let _snapshot_handle = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
    entry.size = size_of::<ProcessEntry>() as u32;
    let mut result = unsafe { Process32FirstW(snapshot, &mut entry) };
    let mut pids = Vec::new();
    while result != 0 {
        let name_end = entry
            .name
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(entry.name.len());
        let name = String::from_utf16_lossy(&entry.name[..name_end]);
        if name.eq_ignore_ascii_case("MythCool.exe")
            || name.eq_ignore_ascii_case("MythCoolLauncher.exe")
        {
            pids.push(entry.pid);
        }
        result = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_NO_MORE_FILES) {
        return Err(format!("could not read the process list: {error}"));
    }
    Ok(pids)
}
