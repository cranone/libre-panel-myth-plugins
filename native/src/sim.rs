// Test-only transport. No Windows USB symbols are linked.
pub struct Usb;
pub struct Device<'a> {
    pub path: String,
    _owner: &'a Usb,
}
impl Usb {
    pub fn load() -> Result<Self, String> {
        Ok(Self)
    }
    pub fn scan(&mut self) -> Result<Vec<Device<'_>>, String> {
        Ok(["MCVKC030360*0960S123", "MCVKA080320*0240S123"]
            .into_iter()
            .map(|p| Device {
                path: p.into(),
                _owner: self,
            })
            .collect())
    }
}
impl Device<'_> {
    pub fn open(self) -> Result<Self, String> {
        Ok(self)
    }
    pub fn report(&self, cmd: &[u8], _: bool) -> Result<[u8; 8], String> {
        if cmd[0] != 0xf5 {
            return Ok([0; 8]);
        }
        let mut flash = vec![0x5a, 0xa5, self.path.len() as u8];
        flash.extend(self.path.as_bytes());
        flash.resize(32, 0);
        let i = (cmd[3] - 0xe0) as usize;
        Ok(flash[i..i + 8].try_into().unwrap())
    }
    pub fn write_frame(&self, frame: &mut [u8]) -> Result<(), String> {
        if frame.len()
            != if self.path.starts_with("MCVKA") {
                153616
            } else {
                691216
            }
        {
            return Err("Wrong simulated panel".into());
        }
        if let Some(dir) = std::env::var_os("MYTH_SIM_DIR") {
            let root = std::path::PathBuf::from(dir);
            if root.join("offline").exists() {
                return Err("Simulated disconnect".into());
            }
            std::fs::write(root.join(&self.path[..7]), frame).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
