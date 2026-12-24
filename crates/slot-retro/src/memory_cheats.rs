//! RetroArch's memory cheats (its "handler 1"): values slot. writes itself
//! into the core's work RAM before each frame, for the systems whose cores
//! apply no code of their own (Lynx, Neo Geo Pocket) and for the few games
//! of the others whose cheats only exist this way.
//!
//! In slot.'s cheat files such a cheat is one code, its parts joined by "+":
//!
//! ```text
//! mem:<address>=<value>[,w<bytes>][,be][,m<mask>][,x<count>:<step>:<add>][,inc|,dec]
//! ```
//!
//! Numbers are hexadecimal, but for the width and the repeat. The address
//! counts from the start of the work RAM, as in RetroArch.

/// Marks a code slot. applies itself.
pub const MEMORY_CHEAT: &str = "mem:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change { Set, Increase, Decrease }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryCheat {
    address: usize,
    value: u32,
    /// 1, 2 or 4 bytes.
    width: usize,
    big_endian: bool,
    /// The bits written, for a value of one byte.
    mask: u8,
    count: u32,
    step: usize,
    add: u32,
    change: Change,
}

/// The parts of a "mem:" code. None when any of them can't be read: half a
/// cheat could leave the game in a state it never expects.
pub fn parse(code: &str) -> Option<Vec<MemoryCheat>> {
    code.strip_prefix(MEMORY_CHEAT)?.split('+').map(part).collect()
}

fn part(text: &str) -> Option<MemoryCheat> {
    let mut fields = text.trim().split(',');
    let (address, value) = fields.next()?.split_once('=')?;
    let mut cheat = MemoryCheat {
        address: usize::from_str_radix(address, 16).ok()?,
        value: u32::from_str_radix(value, 16).ok()?,
        width: 1, big_endian: false, mask: 0xff,
        count: 1, step: 1, add: 0, change: Change::Set,
    };
    for field in fields {
        match field {
            "w2" => cheat.width = 2,
            "w4" => cheat.width = 4,
            "be" => cheat.big_endian = true,
            "inc" => cheat.change = Change::Increase,
            "dec" => cheat.change = Change::Decrease,
            _ => if let Some(mask) = field.strip_prefix('m') {
                cheat.mask = u8::from_str_radix(mask, 16).ok()?;
            } else {
                let mut repeat = field.strip_prefix('x')?.split(':');
                cheat.count = repeat.next()?.parse().ok()?;
                cheat.step = repeat.next()?.parse().ok()?;
                cheat.add = repeat.next()?.parse().ok()?;
                if repeat.next().is_some() { return None; }
            },
        }
    }
    // More than the largest work RAM: a broken file, not a cheat.
    (cheat.count <= 0x10_0000).then_some(cheat)
}

/// The byte at `address` of the work RAM, its regions one after the other.
fn byte<'a>(regions: &'a mut [&mut [u8]], mut address: usize) -> Option<&'a mut u8> {
    for region in regions {
        if address < region.len() { return region.get_mut(address); }
        address -= region.len();
    }
    None
}

impl MemoryCheat {
    /// Which byte of the value is at `at` of its address.
    fn shift(&self, at: usize) -> u32 {
        8 * (if self.big_endian { self.width - 1 - at } else { at }) as u32
    }

    /// Writes the cheat. Nothing outside the work RAM is ever touched.
    pub fn apply(&self, regions: &mut [&mut [u8]]) {
        let mut value = match self.change {
            Change::Set => self.value,
            Change::Increase | Change::Decrease => {
                let mut now = 0u32;
                for at in 0..self.width {
                    let Some(byte) = byte(regions, self.address.saturating_add(at)) else { return };
                    now |= u32::from(*byte) << self.shift(at);
                }
                if self.change == Change::Increase { now.wrapping_add(self.value) }
                else { now.wrapping_sub(self.value) }
            }
        };
        let mut address = self.address;
        for _ in 0..self.count {
            for at in 0..self.width {
                let Some(byte) = byte(regions, address.saturating_add(at)) else { return };
                let new = (value >> self.shift(at)) as u8;
                *byte = if self.width == 1 { *byte & !self.mask | new & self.mask } else { new };
            }
            value = value.wrapping_add(self.add);
            address = address.saturating_add(self.step.saturating_mul(self.width));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(code: &str, ram: &mut [u8]) {
        let (first, second) = ram.split_at_mut(8);
        for cheat in parse(code).expect(code) { cheat.apply(&mut [&mut *first, &mut *second]); }
    }

    #[test]
    fn values_are_written_as_retroarch_writes_them() {
        let mut ram = [0u8; 16];
        run("mem:2=3C", &mut ram);
        assert_eq!(ram[2], 0x3c);
        // Across the two regions, one after the other.
        run("mem:7=1234,w2", &mut ram);
        assert_eq!(ram[7..9], [0x34, 0x12]);
        run("mem:7=1234,w2,be", &mut ram);
        assert_eq!(ram[7..9], [0x12, 0x34]);
        // Nine lives, 8 apart, each one more than the last.
        run("mem:0=9,x2:8:1", &mut ram);
        assert_eq!((ram[0], ram[8]), (9, 10));
        // One bit, its neighbours kept.
        ram[1] = 0b1010_0000;
        run("mem:1=FF,m1", &mut ram);
        assert_eq!(ram[1], 0b1010_0001);
        run("mem:1=1,inc", &mut ram);
        run("mem:1=2,dec", &mut ram);
        assert_eq!(ram[1], 0b1010_0000);
    }

    #[test]
    fn nothing_past_the_work_ram_and_no_half_cheat() {
        let mut ram = [0u8; 16];
        run("mem:F=1,x99:1:0", &mut ram);
        assert_eq!(ram[15], 1);
        run("mem:FFFFFFFF=1", &mut ram);
        assert_eq!(ram.iter().filter(|b| **b != 0).count(), 1);
        assert_eq!(parse("mem:0D08=??"), None);
        assert_eq!(parse("mem:10=1+20=??"), None);
        assert_eq!(parse("mem:10=1+20=2").map(|c| c.len()), Some(2));
        assert_eq!(parse("0D08:05"), None);
        assert_eq!(parse("mem:10=1,x1:2:3:4"), None);
    }
}
