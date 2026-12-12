use crate::libusb::Device;
use std::time::Instant;

const FLASH_OFFSETS: [u8; 4] = [0xe0, 0xe8, 0xf0, 0xf8];
const FLASH_SIGNATURE: [u8; 2] = [0x5a, 0xa5];
const FRAME_TRAILER: [u8; 8] = [0xff, 0xc0, 0, 0, 0, 0, 0, 0];
const UYVY_422: u8 = 0x22;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    MCVKA08,
    MCVKC03,
}

impl Profile {
    pub fn model(self) -> &'static str {
        match self {
            Self::MCVKA08 => "MCVKA08",
            Self::MCVKC03 => "MCVKC03",
        }
    }

    pub fn dimensions(self) -> (u16, u16, u8) {
        match self {
            Self::MCVKA08 => (320, 240, 0x94),
            Self::MCVKC03 => (360, 960, 0xa0),
        }
    }

    pub fn pixel_bytes(self) -> usize {
        let (width, height, _) = self.dimensions();
        usize::from(width) * usize::from(height) * 2
    }

    fn from_serial(serial: &str) -> Option<Self> {
        if serial.starts_with("MCVKA080320*0240S") {
            Some(Self::MCVKA08)
        } else if serial.starts_with("MCVKC030360*0960S") {
            Some(Self::MCVKC03)
        } else {
            None
        }
    }

    fn canvas(self, x: u16, y: u16) -> (u16, u16, u16, u16) {
        let (width, height, _) = self.dimensions();
        match self {
            Self::MCVKA08 => (x, y, width, height),
            // The VK03 scans the wire image 90 degrees counterclockwise.
            Self::MCVKC03 => (y, width - 1 - x, height, width),
        }
    }
}

pub struct Panel<'usb> {
    device: Device<'usb>,
    pub serial: String,
    pub profile: Profile,
    frame: Vec<u8>,
    pub sent_frames: u64,
    last_keepalive: Option<Instant>,
}

impl<'usb> Panel<'usb> {
    pub fn identify(device: Device<'usb>) -> Result<Self, String> {
        let serial = read_serial(&device)?;
        let profile = Profile::from_serial(&serial)
            .ok_or_else(|| format!("{}: unsupported panel identity {serial}", device.path))?;
        Ok(Self {
            device,
            serial,
            profile,
            frame: Vec::new(),
            sent_frames: 0,
            last_keepalive: None,
        })
    }

    pub fn set_pixels(&mut self, pixels: &[u8]) -> Result<(), String> {
        if pixels.len() != self.profile.pixel_bytes() {
            return Err(format!(
                "invalid raster length for {}",
                self.profile.model()
            ));
        }
        if self.frame.is_empty() {
            self.frame = frame_header(self.profile);
            self.frame.extend_from_slice(pixels);
            self.frame.extend(FRAME_TRAILER);
        } else {
            self.frame[8..8 + pixels.len()].copy_from_slice(pixels);
        }
        Ok(())
    }

    pub fn start_prepared(&mut self) -> Result<(), String> {
        if self.frame.is_empty() {
            return Err("panel has no initial frame".into());
        }
        let device = &self.device;
        send(
            device,
            &[
                (&[0xa6, 0x03, 0x03], false),
                (&[0xb5, 0xc5, 0x58], true),
                (&[0xb6, 0xde, 0xee, 0x01], false),
                (&[0xa6, 0x07, 0x01, 0x02], false),
                (&[0xb5, 0xc4, 0x54], true),
                (&[0xa6, 0x05], false),
                (&[0xb5, 0xc5, 0x55], true),
                (&[0xb5, 0xf0, 0x04], true),
                (&[0xb6, 0xf0, 0x04, 0x6d], false),
            ],
        )?;

        // The controller needs its Flash and EDID data during cold start.
        self.check_identity()?;
        for [high, low] in [
            [0xc4, 0x24],
            [0xc6, 0x50],
            [0xc3, 0x0f],
            [0xff, 0x00],
            [0xf0, 0x00],
            [0x00, 0x31],
            [0x00, 0x30],
            [0x00, 0x32],
            [0x00, 0x32],
        ] {
            device.report(&[0xb5, high, low], true)?;
        }
        for offset in (0..=0x7c).step_by(4) {
            device.report(&[0xb5, 0xc0, offset], true)?;
        }
        self.check_identity()?;
        device.report(&[0xb5, 0x00, 0x32], true)?;

        let (width, height, vic) = self.profile.dimensions();
        let [width_msb, width_lsb] = width.to_be_bytes();
        let [height_msb, height_lsb] = height.to_be_bytes();
        send(
            device,
            &[
                (&[0xa6, 0x05], false),
                (&[0xb5, 0xc5, 0x55], true),
                (&[0xb5, 0xf5, 0x07], true),
                (&[0xb6, 0xf5, 0x07, 0x02], false),
                (&[0xa6, 0x04], false),
                (&[0xb5, 0xc5, 0x55], true),
                (&[0xb5, 0x00, 0x32], true),
                (&[0xa6, 0x03, 0x03], false),
                (&[0xb5, 0xc5, 0x58], true),
                (
                    &[
                        0xa6, 0x01, width_msb, width_lsb, height_msb, height_lsb, UYVY_422,
                    ],
                    false,
                ),
                (&[0xb5, 0xc5, 0x55], true),
                (
                    &[
                        0xa6, 0x02, vic, 0, width_msb, width_lsb, height_msb, height_lsb,
                    ],
                    false,
                ),
                (&[0xb5, 0xc5, 0x57], true),
                (&[0xa6, 0x04, 0x01], false),
                (&[0xb5, 0xc5, 0x55], true),
                (&[0xb6, 0xf2, 0x4e], false),
                (&[0xb5, 0x00, 0x32], true),
                (&[0xb5, 0xf2, 0x42], true),
            ],
        )?;

        self.send_frame()?;
        send(
            &self.device,
            &[
                (&[0xb5, 0xf5, 0x07], true),
                (&[0xb6, 0xf5, 0x07], false),
                (&[0xa6, 0x05, 0x01], false),
                (&[0xb5, 0xc5, 0x55], true),
            ],
        )?;
        Ok(())
    }

    fn check_identity(&self) -> Result<(), String> {
        if self.serial != read_serial(&self.device)? {
            return Err(format!(
                "{}: panel identity changed during initialization",
                self.device.path
            ));
        }
        Ok(())
    }

    pub fn send_frame(&mut self) -> Result<(), String> {
        self.keepalive()?;
        self.device.write_frame(&mut self.frame)?;
        self.sent_frames += 1;
        Ok(())
    }

    pub fn keepalive(&mut self) -> Result<(), String> {
        if self
            .last_keepalive
            .is_none_or(|time| time.elapsed().as_millis() >= 175)
        {
            self.device.report(&[0xb5, 0x00, 0x32], true)?;
            self.last_keepalive = Some(Instant::now());
        }
        Ok(())
    }
}

fn send(device: &Device<'_>, commands: &[(&[u8], bool)]) -> Result<(), String> {
    for &(command, read_reply) in commands {
        device.report(command, read_reply)?;
    }
    Ok(())
}

fn read_serial(device: &Device<'_>) -> Result<String, String> {
    let mut data = [0; 32];
    for (index, offset) in FLASH_OFFSETS.into_iter().enumerate() {
        let reply = device.report(&[0xf5, 0, 0x1f, offset], true)?;
        data[index * 8..(index + 1) * 8].copy_from_slice(&reply);
    }
    parse_serial(&data).map_err(|error| format!("{}: {error}", device.path))
}

fn parse_serial(data: &[u8]) -> Result<String, String> {
    let body = data.strip_prefix(&FLASH_SIGNATURE).ok_or_else(|| {
        format!(
            "missing panel Flash signature (first bytes {:02X?})",
            &data[..data.len().min(3)]
        )
    })?;
    let (&length, bytes) = body
        .split_first()
        .ok_or("missing panel Flash serial length")?;
    let serial = bytes
        .get(..usize::from(length))
        .ok_or("truncated panel Flash serial")?;
    if serial.is_empty() {
        return Err("empty panel Flash serial".into());
    }
    if let Some((offset, byte)) = serial
        .iter()
        .enumerate()
        .find(|(_, byte)| !byte.is_ascii_graphic())
    {
        return Err(format!(
            "invalid panel Flash serial byte {byte:#04x} at offset {offset}"
        ));
    }
    Ok(String::from_utf8(serial.to_vec()).expect("ASCII serial"))
}

fn frame_header(profile: Profile) -> Vec<u8> {
    let (width, height, _) = profile.dimensions();
    let mut frame = Vec::with_capacity(16 + profile.pixel_bytes());
    frame.extend([
        0xff,
        0,
        0,
        0,
        0,
        (width >> 4) as u8,
        ((width & 0x0f) << 4 | height >> 8) as u8,
        height as u8,
    ]);
    frame
}

#[cfg(test)]
fn test_frame(profile: Profile, flip: bool) -> Vec<u8> {
    let (width, height, _) = profile.dimensions();
    let mut frame = frame_header(profile);
    let color_at = |x, y| {
        let (mut x, mut y, canvas_w, canvas_h) = profile.canvas(x, y);
        if flip {
            x = canvas_w - 1 - x;
            y = canvas_h - 1 - y;
        }
        pattern_pixel(x, y, canvas_w, canvas_h)
    };
    for y in 0..height {
        for x in (0..width).step_by(2) {
            frame.extend(uyvy_pair(color_at(x, y), color_at(x + 1, y)));
        }
    }
    frame.extend(FRAME_TRAILER);
    frame
}

type Rgb = [i32; 3];

#[cfg(test)]
fn pattern_pixel(x: u16, y: u16, width: u16, height: u16) -> Rgb {
    const WHITE: Rgb = [255, 255, 255];
    const BLACK: Rgb = [0, 0, 0];
    const BARS: [Rgb; 7] = [
        [235, 235, 235],
        [235, 235, 0],
        [0, 235, 235],
        [0, 235, 0],
        [235, 0, 235],
        [235, 0, 0],
        [0, 0, 235],
    ];
    let middle = width / 2;
    let center_distance = x.abs_diff(middle);
    let arrow_top = height / 8;
    let arrow_head = height / 8;
    let arrow_bottom = 3 * height / 8;
    if center_distance <= height / 5 && y >= height / 12 && y < height / 2 {
        let in_head =
            y >= arrow_top && y < arrow_top + arrow_head && center_distance <= y - arrow_top;
        let in_stem =
            y >= arrow_top + arrow_head && y < arrow_bottom && center_distance <= height / 24;
        return if in_head || in_stem { WHITE } else { BLACK };
    }
    if y >= 3 * height / 4 {
        return if x < width / 8 { WHITE } else { BLACK };
    }
    BARS[usize::from(x) * BARS.len() / usize::from(width)]
}

fn uyvy_pair([r0, g0, b0]: Rgb, [r1, g1, b1]: Rgb) -> [u8; 4] {
    let r = r0 + r1;
    let g = g0 + g1;
    let b = b0 + b1;
    let y = |r, g, b| (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
    let u = (((-38 * r - 74 * g + 112 * b + 256) >> 9) + 128) as u8;
    let v = (((112 * r - 94 * g - 18 * b + 256) >> 9) + 128) as u8;
    [u, y(r0, g0, b0), v, y(r1, g1, b1)]
}

#[allow(dead_code)]
pub fn encode(profile: Profile, rgb: &[u8], light: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(profile.pixel_bytes());
    encode_into(profile, rgb, light, &mut out);
    out
}

pub fn encode_into(profile: Profile, rgb: &[u8], light: u32, out: &mut Vec<u8>) {
    out.clear();
    let (width, height, _) = profile.dimensions();
    let pixel = |x, y| {
        let (cx, cy, w, _) = profile.canvas(x, y);
        let index = (cy as usize * w as usize + cx as usize) * 3;
        std::array::from_fn(|i| (rgb[index + i] as i32 * light as i32 + 50) / 100)
    };
    for y in 0..height {
        for x in (0..width).step_by(2) {
            out.extend(uyvy_pair(pixel(x, y), pixel(x + 1, y)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_identity_selects_the_matching_panel() {
        let mut flash = [0xff; 32];
        let sample = b"MCVKA080320*0240S000000000";
        flash[..2].copy_from_slice(&FLASH_SIGNATURE);
        flash[2] = sample.len() as u8;
        flash[3..3 + sample.len()].copy_from_slice(sample);
        flash[3 + sample.len()] = 0x91;
        assert_eq!(
            Profile::from_serial(&parse_serial(&flash).unwrap()),
            Some(Profile::MCVKA08)
        );
        assert_eq!(Profile::from_serial("MCVKA080240*0320S000000000"), None);
        assert_eq!(
            Profile::from_serial("MCVKC030360*0960S000000000"),
            Some(Profile::MCVKC03)
        );
        flash[1] = 0;
        assert!(parse_serial(&flash).is_err());
    }

    #[test]
    fn test_patterns_match_both_wire_geometries() {
        for (profile, length, header) in [
            (
                Profile::MCVKA08,
                153_616,
                [0xff, 0, 0, 0, 0, 0x14, 0x00, 0xf0],
            ),
            (
                Profile::MCVKC03,
                691_216,
                [0xff, 0, 0, 0, 0, 0x16, 0x83, 0xc0],
            ),
        ] {
            let frame = test_frame(profile, false);
            assert_eq!(frame.len(), length);
            assert_eq!(frame[..8], header);
            assert_eq!(frame[length - 8..], FRAME_TRAILER);
            assert_ne!(frame, test_frame(profile, true));
        }
        assert_eq!(Profile::MCVKC03.canvas(359, 0), (0, 0, 960, 360));
        assert_eq!(Profile::MCVKC03.canvas(0, 959), (959, 359, 960, 360));
    }

    #[test]
    fn uyvy_pair_encodes_studio_range_colors() {
        assert_eq!(uyvy_pair([255, 255, 255], [0, 0, 0]), [128, 235, 128, 16]);
        assert_eq!(uyvy_pair([255, 0, 0], [255, 0, 0]), [90, 82, 240, 82]);
    }
}
include!("../../tests/encode.rs");
