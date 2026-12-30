//! Sensors from the System Management Controller (AppleSMC user client): temperatures, fans, system power.
//! Read-only: this module never writes a key. Temperature key names differ per chip, so they are
//! discovered once by listing every key and keeping the plausible CPU ("Tp", "Te") and GPU ("Tg") ones.
use crate::Fan;
use crate::cf::*;
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vers {
    major: u8,
    minor: u8,
    build: u8,
    reserved: u8,
    release: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PLimit {
    version: u16,
    length: u16,
    cpu: u32,
    gpu: u32,
    mem: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyInfo {
    size: u32,
    ty: u32,
    attr: u8,
}

/// The SMC user client's request/reply record.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyData {
    key: u32,
    vers: Vers,
    plimit: PLimit,
    info: KeyInfo,
    result: u8,
    status: u8,
    cmd: u8,
    index: u32,
    bytes: [u8; 32],
}
const _: () = assert!(std::mem::size_of::<KeyData>() == 80);

const SELECTOR: u32 = 2;
const CMD_READ: u8 = 5;
const CMD_INDEX: u8 = 8;
const CMD_INFO: u8 = 9;
const MAX_KEYS: usize = 16;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceOpen(service: io_object_t, task: mach_port_t, ty: u32, conn: *mut io_connect_t) -> kern_return_t;
    fn IOServiceClose(conn: io_connect_t) -> kern_return_t;
    fn IOConnectCallStructMethod(
        conn: io_connect_t,
        selector: u32,
        input: *const c_void,
        in_size: usize,
        output: *mut c_void,
        out_size: *mut usize,
    ) -> kern_return_t;
}

fn fcc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// SMC value bytes to a number, by the key's declared type.
fn decode(ty: u32, b: &[u8]) -> Option<f32> {
    let two = || b.get(..2).map(|s| [s[0], s[1]]);
    let four = || b.get(..4).map(|s| [s[0], s[1], s[2], s[3]]);
    Some(match &ty.to_be_bytes() {
        b"flt " => f32::from_le_bytes(four()?),
        b"fpe2" => u16::from_be_bytes(two()?) as f32 / 4.0,
        b"sp78" => i16::from_be_bytes(two()?) as f32 / 256.0,
        b"ui8 " => *b.first()? as f32,
        b"si8 " => *b.first()? as i8 as f32,
        b"ui16" => u16::from_be_bytes(two()?) as f32,
        b"si16" => i16::from_be_bytes(two()?) as f32,
        b"ui32" => u32::from_be_bytes(four()?) as f32,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Key {
    code: u32,
    info: KeyInfo,
}

pub struct SmcReader {
    conn: io_connect_t,
    scanned: bool,
    cpu: Vec<Key>,
    gpu: Vec<Key>,
    battery: Vec<Key>,
    fans: Vec<(Key, f32, f32)>,
    power: Option<Key>,
}

impl Drop for SmcReader {
    fn drop(&mut self) {
        if self.conn != 0 {
            unsafe { IOServiceClose(self.conn) };
        }
    }
}

impl SmcReader {
    pub fn new() -> Self {
        let mut conn = 0;
        let service = unsafe { IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching(c"AppleSMC".as_ptr()) as _) };
        if service != 0 {
            if unsafe { IOServiceOpen(service, libc::mach_task_self(), 0, &mut conn) } != 0 {
                conn = 0;
            }
            unsafe { IOObjectRelease(service) };
        }
        Self { conn, scanned: false, cpu: Vec::new(), gpu: Vec::new(), battery: Vec::new(), fans: Vec::new(), power: None }
    }

    fn call(&self, input: &KeyData) -> Option<KeyData> {
        let mut out = KeyData::default();
        let mut size = std::mem::size_of::<KeyData>();
        let kr = unsafe {
            IOConnectCallStructMethod(self.conn, SELECTOR, input as *const _ as *const c_void, size, &mut out as *mut _ as *mut c_void, &mut size)
        };
        (kr == 0 && out.result == 0).then_some(out)
    }

    fn info(&self, code: u32) -> Option<Key> {
        let out = self.call(&KeyData { key: code, cmd: CMD_INFO, ..Default::default() })?;
        Some(Key { code, info: out.info })
    }

    fn value(&self, k: &Key) -> Option<f32> {
        let req = KeyData { key: k.code, info: KeyInfo { size: k.info.size, ..Default::default() }, cmd: CMD_READ, ..Default::default() };
        let out = self.call(&req)?;
        decode(k.info.ty, &out.bytes[..(k.info.size as usize).min(32)])
    }

    fn named(&self, s: &[u8; 4]) -> Option<f32> {
        self.value(&self.info(fcc(s))?)
    }

    fn scan(&mut self) {
        self.scanned = true;
        let count = self.named(b"#KEY").unwrap_or(0.0) as u32;
        for i in 0..count {
            let Some(out) = self.call(&KeyData { cmd: CMD_INDEX, index: i, ..Default::default() }) else { continue };
            let name = out.key.to_be_bytes();
            // Tp/Te: CPU clusters, Tg: GPU, TB: battery cells.
            let group = match &name[..2] {
                b"Tp" | b"Te" => 0,
                b"Tg" => 1,
                b"TB" => 2,
                _ => continue,
            };
            let Some(k) = self.info(out.key) else { continue };
            if &k.info.ty.to_be_bytes() != b"flt " || !self.value(&k).is_some_and(|t| (10.0..=130.0).contains(&t)) {
                continue;
            }
            match group {
                0 => self.cpu.push(k),
                1 => self.gpu.push(k),
                _ => self.battery.push(k),
            }
        }
        // Keep an evenly spread subset: the average stays representative and a read stays a few ms.
        for keys in [&mut self.cpu, &mut self.gpu] {
            if keys.len() > MAX_KEYS {
                let step = keys.len() as f32 / MAX_KEYS as f32;
                *keys = (0..MAX_KEYS).map(|i| keys[(i as f32 * step) as usize]).collect();
            }
        }
        let fans = self.named(b"FNum").unwrap_or(0.0) as u8;
        for f in 0..fans.min(4) {
            let key = |s: &[u8; 2]| fcc(&[b'F', b'0' + f, s[0], s[1]]);
            if let Some(ac) = self.info(key(b"Ac")) {
                let min = self.info(key(b"Mn")).and_then(|k| self.value(&k)).unwrap_or(0.0);
                let max = self.info(key(b"Mx")).and_then(|k| self.value(&k)).unwrap_or(0.0);
                self.fans.push((ac, min, max));
            }
        }
        self.power = self.info(fcc(b"PSTR"));
    }

    fn avg(&self, keys: &[Key]) -> Option<f32> {
        let (mut sum, mut n) = (0.0, 0);
        for k in keys {
            if let Some(t) = self.value(k).filter(|t| (5.0..=150.0).contains(t)) {
                sum += t;
                n += 1;
            }
        }
        (n > 0).then(|| sum / n as f32)
    }

    pub fn read(&mut self, out: &mut crate::Sensors) {
        if self.conn == 0 {
            return;
        }
        if !self.scanned {
            self.scan();
        }
        out.cpu_c = self.avg(&self.cpu);
        out.gpu_c = self.avg(&self.gpu);
        out.battery_c = self.avg(&self.battery);
        out.system_w = self.power.and_then(|k| self.value(&k)).filter(|w| *w >= 0.0);
        out.fans.clear();
        for &(k, min, max) in &self.fans {
            out.fans.push(Fan { rpm: self.value(&k).unwrap_or(0.0).max(0.0), min, max });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_types() {
        assert_eq!(decode(fcc(b"flt "), &42.5f32.to_le_bytes()), Some(42.5));
        assert_eq!(decode(fcc(b"fpe2"), &[0x17, 0x70]), Some(1500.0));
        assert_eq!(decode(fcc(b"sp78"), &[0x2d, 0x80]), Some(45.5));
        assert_eq!(decode(fcc(b"ui8 "), &[7]), Some(7.0));
        assert_eq!(decode(fcc(b"ui16"), &[0x01, 0x00]), Some(256.0));
        assert_eq!(decode(fcc(b"ui32"), &[0, 0, 0x0b, 0xb8]), Some(3000.0));
        assert_eq!(decode(fcc(b"si8 "), &[0xff]), Some(-1.0));
        assert_eq!(decode(fcc(b"flt "), &[1, 2]), None);
        assert_eq!(decode(fcc(b"????"), &[0; 4]), None);
        assert_eq!(fcc(b"#KEY").to_be_bytes(), *b"#KEY");
    }

    #[test]
    fn reads_live() {
        let mut r = SmcReader::new();
        let mut s = crate::Sensors::default();
        let t = std::time::Instant::now();
        r.read(&mut s);
        let first = t.elapsed();
        let t = std::time::Instant::now();
        r.read(&mut s);
        println!("scan+read {first:?}, read {:?}, cpu keys {}, gpu keys {}, {s:?}", t.elapsed(), r.cpu.len(), r.gpu.len());
    }
}
