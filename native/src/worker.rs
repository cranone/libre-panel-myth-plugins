use crate::{
    libusb::Usb,
    panel::{Panel, Profile, encode_into},
};
use std::sync::mpsc::RecvTimeoutError;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
const MODELS: [Profile; 2] = [Profile::MCVKA08, Profile::MCVKC03];
use std::sync::{Arc, Mutex};
pub type Shared = Arc<Mutex<Inbox>>;
#[derive(Default)]
pub struct Inbox {
    pub rgb: Vec<u8>,
    pub pending: bool,
    pub error: Option<String>,
    pub bytes: u64,
    pub inputs: u64,
    pub size: usize,
}
pub struct Settings {
    fps: u8,
    warm: u8,
    seconds: u8,
}
impl Settings {
    pub fn default_for(i: usize) -> Self {
        Self {
            fps: [15, 30][i],
            warm: [5, 10][i],
            seconds: 2,
        }
    }
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let &[fps, warm, seconds] = data else {
            return Err("Expected three settings".into());
        };
        if !(1..=60).contains(&fps) || !(1..=fps).contains(&warm) || seconds > 30 {
            return Err("Invalid FPS or warmup duration".into());
        }
        Ok(Self { fps, warm, seconds })
    }
}
pub enum Op {
    Open(usize, Shared, Settings),
    Wake,
    Counter(u32),
    Light(u32),
    Status,
    Close,
}
pub struct Request {
    pub id: u64,
    pub op: Op,
    pub reply: mpsc::Sender<Result<u64, String>>,
}
struct Slot {
    shared: Shared,
    settings: Settings,
    stats: [u64; 6],
    pixels: Vec<u8>,
    id: u64,
    serial: String,
    rgb: Vec<u8>,
    light: u32,
    dirty: bool,
    bytes: u64,
    err: Option<String>,
}
struct Link<'a> {
    panel: Panel<'a>,
    next: Instant,
    started: Option<Instant>,
    last: Option<Instant>,
}
impl Link<'_> {
    fn flush(&mut self, s: &mut Slot, force: bool) -> Result<(), String> {
        let now = Instant::now();
        if !force && now < self.next {
            return self.panel.keepalive();
        }
        {
            let mut q = s.shared.lock().unwrap();
            if q.pending {
                std::mem::swap(&mut q.rgb, &mut s.rgb);
                q.pending = false;
                s.dirty = true;
            }
        }
        if s.rgb.is_empty() {
            return Ok(());
        }
        if !s.dirty
            && self
                .last
                .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
        {
            return self.panel.keepalive();
        }
        if force {
            std::thread::sleep(self.next.saturating_duration_since(now));
        }
        let begin = Instant::now();
        let changed = s.dirty;
        if changed || self.last.is_none() {
            encode_into(self.panel.profile, &s.rgb, s.light, &mut s.pixels);
            self.panel.set_pixels(&s.pixels)?;
        }
        let ready = Instant::now();
        if self.last.is_none() {
            self.panel.start_prepared()?
        } else {
            self.panel.send_frame()?
        }
        let done = Instant::now();
        let first = *self.started.get_or_insert(done);
        let fps = if self.panel.sent_frames <= 2 {
            5.min(s.settings.fps)
        } else if first.elapsed() < Duration::from_secs(s.settings.seconds.into()) {
            s.settings.warm
        } else {
            s.settings.fps
        };
        let period = Duration::from_nanos(1_000_000_000 / u64::from(fps));
        self.next = if self.panel.sent_frames <= 2 {
            done + period
        } else if begin >= self.next + period {
            begin + period
        } else {
            self.next + period
        };
        self.last = Some(done);
        s.stats[if changed { 1 } else { 2 }] += 1;
        s.stats[4] += (ready - begin).as_micros() as u64;
        s.stats[5] += (done - ready).as_micros() as u64;
        s.bytes += (16 + self.panel.profile.pixel_bytes()) as u64;
        s.shared.lock().unwrap().bytes = s.bytes;
        s.dirty = false;
        Ok(())
    }
}
fn pick(names: &[&str], want: &str) -> Result<usize, String> {
    let mut found = names.iter().enumerate().filter(|(_, n)| **n == want);
    let first = found
        .next()
        .ok_or_else(|| format!("{want} not found; check MI_03 libusb0 and close Myth.Cool"))?;
    if found.next().is_some() {
        return Err(format!("Multiple {want} devices"));
    }
    Ok(first.0)
}
fn scan<'a>(usb: &'a mut Usb, slots: &mut [Option<Slot>; 2]) -> [Option<Link<'a>>; 2] {
    let mut panels = vec![];
    let mut error = None;
    match usb.scan() {
        Err(e) => error = Some(e),
        Ok(list) => {
            for dev in list {
                match dev.open().and_then(Panel::identify) {
                    Ok(p) => panels.push(p),
                    Err(e) => error = Some(e),
                }
            }
        }
    }
    std::array::from_fn(|i| {
        let names: Vec<_> = panels.iter().map(|p| p.profile.model()).collect();
        match pick(&names, MODELS[i].model()) {
            Ok(j) => {
                let panel = panels.swap_remove(j);
                if let Some(s) = &mut slots[i] {
                    s.shared.lock().unwrap().error = None;
                    if !s.serial.is_empty() && s.serial != panel.serial {
                        s.err = Some("Panel identity changed".into());
                        s.shared.lock().unwrap().error = s.err.clone();
                        return None;
                    }
                    s.serial = panel.serial.clone();
                    s.err = None;
                }
                Some(Link {
                    panel,
                    last: None,
                    next: Instant::now(),
                    started: None,
                })
            }
            Err(e) => {
                if let Some(s) = &mut slots[i] {
                    s.err = Some(error.clone().unwrap_or(e));
                    s.shared.lock().unwrap().error = s.err.clone();
                }
                None
            }
        }
    })
}
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
struct Timer;
impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}
pub fn run(rx: mpsc::Receiver<Request>) {
    let mut usb = match Usb::load() {
        Ok(u) => u,
        Err(e) => {
            if let Ok(r) = rx.recv() {
                let _ = r.reply.send(Err(e));
            }
            return;
        }
    };
    let _timer = (unsafe { timeBeginPeriod(1) } == 0).then(|| Timer);
    let mut slots: [Option<Slot>; 2] = [None, None];
    let mut links: [Option<Link<'_>>; 2] = [None, None];
    let mut next_scan = Instant::now();
    loop {
        let mut wait = Duration::from_millis(25);
        for (slot, link) in slots.iter().zip(&links) {
            if let (Some(s), Some(l)) = (slot, link)
                && (s.dirty && !s.rgb.is_empty() || s.shared.lock().unwrap().pending)
            {
                wait = wait.min(l.next.saturating_duration_since(Instant::now()));
            }
        }
        match rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Request { id, op, reply }) => {
                if let Op::Open(i, shared, settings) = op {
                    if slots[i].is_some() {
                        let _ = reply.send(Err("Panel already open".into()));
                        continue;
                    }
                    let id = NEXT.fetch_add(1, Ordering::Relaxed);
                    shared.lock().unwrap().size = MODELS[i].pixel_bytes() / 2 * 3;
                    slots[i] = Some(Slot {
                        shared,
                        settings,
                        stats: [0; 6],
                        pixels: vec![],
                        id,
                        serial: String::new(),
                        rgb: vec![],
                        light: 100,
                        dirty: false,
                        bytes: 0,
                        err: None,
                    });
                    // During a paired open the first scan already identified the other screen.
                    if let Some(cached) = &links[i] {
                        slots[i].as_mut().unwrap().serial = cached.panel.serial.clone();
                    } else {
                        drop(links);
                        links = scan(&mut usb, &mut slots);
                        next_scan = Instant::now() + Duration::from_secs(3);
                    }
                    if links[i].is_none() {
                        let _ = reply.send(Err(slots[i].take().unwrap().err.unwrap()));
                        continue;
                    }
                    let _ = reply.send(Ok(id));
                    continue;
                }
                let result = (|| {
                    let i = slots
                        .iter()
                        .position(|s| s.as_ref().is_some_and(|s| s.id == id))
                        .ok_or("Unknown session")?;
                    if matches!(op, Op::Close) {
                        let mut s = slots[i].take().unwrap();
                        if let Some(mut link) = links[i].take() {
                            link.flush(&mut s, true)?
                        }
                        return Ok(0);
                    }
                    let s = slots[i].as_mut().unwrap();
                    if let Op::Counter(k) = op {
                        return Ok(if k == 0 {
                            s.shared.lock().unwrap().inputs
                        } else {
                            s.stats[k as usize]
                        });
                    }
                    if let Some(e) = &s.err {
                        return Err(e.clone());
                    }
                    match op {
                        Op::Light(n) if s.light != n => {
                            s.light = n;
                            s.dirty = true;
                        }
                        _ => {}
                    }
                    Ok(s.bytes)
                })();
                let _ = reply.send(result);
            }
        }
        if Instant::now() >= next_scan {
            for i in 0..2 {
                if slots[i].is_none() {
                    links[i] = None;
                }
            }
        }
        if Instant::now() >= next_scan && (0..2).any(|i| slots[i].is_some() && links[i].is_none()) {
            drop(links);
            links = scan(&mut usb, &mut slots);
            next_scan = Instant::now() + Duration::from_secs(3);
        }
        for i in 0..2 {
            if let (Some(s), Some(link)) = (&mut slots[i], &mut links[i])
                && let Err(e) = link.flush(s, false)
            {
                next_scan = Instant::now() + Duration::from_secs(1);
                s.stats[3] += 1;
                s.shared.lock().unwrap().error = Some(e.clone());
                s.err = Some(e);
                links[i] = None;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_identity() {
        assert_eq!(pick(&["C", "A"], "A").unwrap(), 1);
        assert!(pick(&["A", "A"], "A").is_err());
        assert!(pick(&["C"], "A").is_err());
    }
}
