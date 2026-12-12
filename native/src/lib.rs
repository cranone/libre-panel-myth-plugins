#[cfg(not(feature = "simulate"))]
mod libusb;
#[cfg(feature = "simulate")]
#[path = "sim.rs"]
mod libusb;
mod panel;
#[cfg(not(feature = "simulate"))]
mod windows;
mod worker;

use std::sync::{Mutex, mpsc};
use worker::{Op, Request, Settings, Shared};

struct Runtime {
    tx: mpsc::Sender<Request>,
    thread: std::thread::JoinHandle<()>,
    active: Vec<(u64, Shared)>,
}
static SERVICE: Mutex<Option<Runtime>> = Mutex::new(None);

fn submit(id: u64, data: &[u8]) -> Result<u64, String> {
    let guard = SERVICE.lock().map_err(|_| "USB service poisoned")?;
    let service = guard.as_ref().ok_or("Driver closed")?;
    let (_, shared) = service
        .active
        .iter()
        .find(|a| a.0 == id)
        .ok_or("Unknown session")?;
    let mut inbox = shared.lock().map_err(|_| "USB inbox poisoned")?;
    if let Some(err) = &inbox.error {
        return Err(err.clone());
    }
    if inbox.size != data.len() {
        return Err("Wrong RGB frame length".into());
    }
    if service.thread.is_finished() {
        return Err("USB worker stopped".into());
    }
    let wake = !inbox.pending;
    inbox.rgb.clear();
    inbox.rgb.extend_from_slice(data);
    inbox.inputs += 1;
    inbox.pending = true;
    let bytes = inbox.bytes;
    drop(inbox);
    if wake {
        let (reply, _) = mpsc::channel();
        service
            .tx
            .send(Request {
                id,
                op: Op::Wake,
                reply,
            })
            .map_err(|_| "USB worker stopped")?;
    }
    Ok(bytes)
}

fn call(id: u64, op: Op) -> Result<u64, String> {
    let mut guard = SERVICE.lock().map_err(|_| "USB service poisoned")?;
    let inbox = match &op {
        Op::Open(_, shared, _) => Some(shared.clone()),
        _ => None,
    };
    let opening = inbox.is_some();
    let closing = matches!(op, Op::Close);
    if guard.is_none() && opening {
        #[cfg(not(feature = "simulate"))]
        if !windows::mythcool_processes()?.is_empty() {
            return Err("Exit Myth.Cool before opening USB".into());
        }
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("myth-usb".into())
            .spawn(move || worker::run(rx))
            .map_err(|e| e.to_string())?;
        *guard = Some(Runtime {
            tx,
            thread,
            active: vec![],
        });
    }
    if closing
        && !guard
            .as_ref()
            .is_some_and(|s| s.active.iter().any(|a| a.0 == id))
    {
        return Ok(0);
    }
    let service = guard.as_mut().ok_or("Driver closed")?;
    let (reply, rx) = mpsc::channel();
    let result = service
        .tx
        .send(Request { id, op, reply })
        .map_err(|_| "USB worker stopped".to_string())
        .and_then(|_| rx.recv().map_err(|_| "USB worker failed".to_string()))
        .and_then(|r| r);
    if let (Some(inbox), Ok(key)) = (inbox, &result) {
        service.active.push((*key, inbox))
    }
    if closing {
        service.active.retain(|key| key.0 != id)
    }
    if service.active.is_empty() || service.thread.is_finished() {
        let old = guard.take().unwrap();
        drop(old.tx);
        let _ = old.thread.join();
    }
    result
}

#[unsafe(no_mangle)]
pub extern "C" fn myth_abi_version() -> u32 {
    1
}

// C caller owns input (len bytes), output (one u64) and error (512 bytes).
// No pointers are retained. Codes: 1 open, 2 submit, 3 brightness, 4 status, 5 close.
#[unsafe(no_mangle)]
unsafe extern "C" fn myth_call(
    op: u32,
    id: u64,
    arg: u32,
    data: *const u8,
    len: u32,
    out: *mut u64,
    error: *mut u8,
) -> i32 {
    if out.is_null() || error.is_null() {
        return -1;
    }
    let result = std::panic::catch_unwind(|| {
        let cmd = match op {
            1 if arg <= 1 => {
                let settings = match len {
                    0 => Settings::default_for(arg as usize),
                    3 if !data.is_null() => {
                        Settings::parse(unsafe { std::slice::from_raw_parts(data, 3) })?
                    }
                    _ => return Err("Invalid settings".into()),
                };
                Op::Open(arg as usize, Shared::default(), settings)
            }
            2 if !data.is_null() && matches!(len, 230400 | 1036800) => {
                return submit(id, unsafe {
                    std::slice::from_raw_parts(data, len as usize)
                });
            }
            3 if arg <= 100 => Op::Light(arg),
            4 => Op::Status,
            5 => Op::Close,
            6 if arg < 6 => Op::Counter(arg),
            _ => return Err("Invalid USB request".to_string()),
        };
        call(id, cmd)
    })
    .unwrap_or_else(|_| Err("Internal USB error".into()));
    match result {
        Ok(n) => {
            unsafe { out.write(n) };
            0
        }
        Err(e) => {
            let n = e.len().min(511);
            unsafe {
                std::ptr::copy_nonoverlapping(e.as_ptr(), error, n);
                error.add(n).write(0)
            };
            -1
        }
    }
}

#[cfg(feature = "simulate")]
#[unsafe(no_mangle)]
pub extern "C" fn myth_simulation() -> u32 {
    1
}
