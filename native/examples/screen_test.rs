//! Usage: screen_test <seconds> <long>:<small> [<long>:<small> ...].
//! Zero disables a panel. One USB owner, fixed schedule, no burst catch-up.
#[cfg(not(feature = "simulate"))]
#[path = "../src/libusb.rs"]
mod libusb;
#[cfg(feature = "simulate")]
#[path = "../src/sim.rs"]
mod libusb;
#[path = "../src/panel.rs"]
mod panel;
#[path = "../src/windows.rs"]
mod windows;
use panel::{Panel, Profile, encode};
use std::{
    io::Write,
    thread,
    time::{Duration, Instant},
};
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
struct Precision;
impl Drop for Precision {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}
const FONT: [u16; 10] = [
    0o75557, 0o26227, 0o71747, 0o71717, 0o55711, 0o74717, 0o74757, 0o71111, 0o75757, 0o75717,
];
fn picture(rgb: &mut [u8], width: usize, n: u32, fps: u32) {
    let h = rgb.len() / 3 / width;
    let x = (n as usize * 164 / fps as usize) % width;
    let y = (n as usize * 96 / fps as usize) % h;
    for (r, row) in rgb.chunks_exact_mut(width * 3).enumerate() {
        row.fill(21);
        for pixel in row[x * 3..(x + 6).min(width) * 3].chunks_exact_mut(3) {
            pixel.copy_from_slice(&[62, 218, 190])
        }
        if r.abs_diff(y) < 4 {
            for px in row.chunks_exact_mut(3) {
                px.copy_from_slice(&[245, 180, 64])
            }
        }
    }
    for (i, d) in format!("{fps:02}  {:05}", n % 100000).bytes().enumerate() {
        if d == 32 {
            continue;
        }
        for k in 0..15 {
            if FONT[(d - 48) as usize] & (1 << (14 - k)) == 0 {
                continue;
            }
            for dy in 0..8 {
                let off =
                    ((h / 2 - 20 + k / 3 * 8 + dy) * width + width / 2 - 144 + i * 32 + k % 3 * 8)
                        * 3;
                rgb[off..off + 24].fill(240);
            }
        }
    }
}
fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}
fn pct(a: &[f64], p: usize) -> f64 {
    a[(a.len() * p).div_ceil(100).saturating_sub(1)]
}
fn run(seconds: u32, plan: &[[u32; 2]]) -> Result<(), String> {
    let rates = plan[0];
    if !windows::mythcool_processes()?.is_empty() {
        return Err("Exit Myth.Cool first".into());
    }
    let mut usb = libusb::Usb::load()?;
    let mut screens: [Option<Panel>; 2] = [None, None];
    for dev in usb.scan()? {
        let p = Panel::identify(dev.open()?)?;
        let i = usize::from(p.profile == Profile::MCVKA08);
        if screens[i].is_some() {
            return Err("Duplicate model".into());
        }
        if rates[i] > 0 {
            screens[i] = Some(p)
        }
    }
    let mut rgb = [vec![0; 960 * 360 * 3], vec![0; 320 * 240 * 3]];

    for i in 0..2 {
        if rates[i] == 0 {
            continue;
        }
        let p = screens[i].as_mut().ok_or("Missing screen")?;
        picture(&mut rgb[i], [960, 320][i], 0, rates[i]);
        p.set_pixels(&encode(p.profile, &rgb[i], 100))?;
        p.start_prepared()
            .map_err(|e| format!("init {} {e}", p.profile.model()))?;
    }
    for &rates in plan {
        if std::path::Path::new("STOP").exists() {
            break;
        }
        eprintln!("testing {}:{}", rates[0], rates[1]);
        let mut history: [Vec<(f64, f64, f64)>; 2] = [vec![], vec![]];
        thread::sleep(Duration::from_millis(120));
        let start = Instant::now();
        let mut next = [0u32; 2];
        let mut fail = None;
        let mut raw = Vec::new();
        while let Some((i, due)) = (0..2)
            .filter(|&i| next[i] < rates[i] * seconds)
            .map(|i| (i, next[i] as f64 / rates[i] as f64))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            let now = start.elapsed().as_secs_f64();
            if now >= seconds as f64 {
                break;
            }
            if due > now {
                thread::sleep(Duration::from_secs_f64(due - now));
                continue;
            }
            let n = (now * rates[i] as f64) as u32;
            next[i] = n + 1;
            let p = screens[i].as_mut().unwrap();
            picture(&mut rgb[i], [960, 320][i], n + 1, rates[i]);
            let t = Instant::now();
            p.set_pixels(&encode(p.profile, &rgb[i], 100))?;
            let ready = Instant::now();
            if let Err(err) = p.send_frame() {
                fail = Some((i, err));
                break;
            }
            let done = Instant::now();
            let row = (ms(done - start), ms(ready - t), ms(done - ready));
            history[i].push(row);
            writeln!(
                raw,
                "{},{},{},{},{:.3},{:.3},{:.3}",
                rates[0],
                rates[1],
                p.profile.model(),
                n,
                row.0,
                row.1,
                row.2
            )
            .unwrap();
        }
        let elapsed = start.elapsed().as_secs_f64();
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open("frames.csv")
            .and_then(|mut f| f.write_all(&raw))
            .map_err(|e| e.to_string())?;
        let mut pass = true;
        for i in 0..2 {
            if rates[i] == 0 {
                continue;
            }
            let h = &history[i];
            let count = h.len();
            if count < 2 {
                pass = false;
                continue;
            }
            let mut dt: Vec<_> = h.windows(2).map(|w| w[1].0 - w[0].0).collect();
            dt.sort_by(f64::total_cmp);
            let fps = count as f64 / elapsed.max(seconds as f64);
            let loss = 100. * (1. - count as f64 / (seconds * rates[i]) as f64);
            let ok = fail.is_none() && fps >= rates[i] as f64 * 0.95 && loss < 1.;
            pass &= ok;
            println!(
                "{},{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{},{}",
                rates[0],
                rates[1],
                screens[i].as_ref().unwrap().profile.model(),
                seconds,
                count,
                fps,
                loss,
                dt.iter().sum::<f64>() / dt.len() as f64,
                pct(&dt, 95),
                pct(&dt, 99),
                dt.last().unwrap(),
                h.iter().map(|x| x.1).sum::<f64>() / count as f64,
                h.iter().map(|x| x.2).sum::<f64>() / count as f64,
                u8::from(fail.as_ref().is_some_and(|a| a.0 == i)),
                if ok {
                    "PASS"
                } else if fail.is_some() {
                    "ABORT"
                } else {
                    "LIMIT"
                }
            );
        }
        if let Some((i, e)) = fail {
            return Err(format!("screen {} at {elapsed:.2}s: {e}", i + 1));
        }
        if !pass {
            break;
        }
    }
    Ok(())
}
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let seconds = args
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| (1..=1800).contains(n))
        .ok_or("duration 1-1800")?;
    let _clock = unsafe { (timeBeginPeriod(1) == 0).then(|| Precision) };
    println!(
        "long,small,model,seconds,completed,fps,miss_pct,mean_ms,p95_ms,p99_ms,max_ms,encode_ms,usb_ms,errors,verdict"
    );
    let mut plan = Vec::new();
    for pair in args {
        let (a, b) = pair.split_once(':').ok_or("expected long:small")?;
        let rates = [a, b].map(|s| s.parse::<u32>().unwrap_or(100));
        if rates == [0, 0] || rates.iter().any(|&n| n > 60) {
            return Err("invalid rates".into());
        }
        plan.push(rates);
    }
    if plan.is_empty()
        || plan
            .iter()
            .any(|r| r.map(|v| v > 0) != plan[0].map(|v| v > 0))
    {
        return Err("Keep active screens the same in all stages".into());
    }
    run(seconds, &plan)
}
