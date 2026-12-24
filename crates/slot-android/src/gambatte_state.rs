//! Gambatte save states across its versions. The format is a list of
//! labelled items (label, NUL, 24-bit big-endian length, bytes) in label
//! order, but the core refuses any state whose size isn't its own. Since
//! May 2026 it saves two Sachen mapper items more: a state from an older
//! RetroArch Gambatte gets them added (0 outside Sachen carts), and slot.
//! leaves them out again when the RetroArch state it replaces had none.
//! Since December 2026 the core reads a state of any size, saves four items
//! more and only the VRAM bank a Game Boy has. slot. gives RetroArch the
//! layout from before, which every version of its Gambatte reads.

/// Added by gambatte-libretro 4ba4c59/4c1b4c2, one byte each.
const SACHEN: [&[u8]; 2] = [b"schnlct", b"schnomk"];

/// Added by gambatte-libretro 633992a, 96dd3d8 and d3529c8. A state without
/// them resumes as it always did.
const DECEMBER: [&[u8]; 4] = [b"blittim", b"blnklcd", b"fepace", b"splchg"];
const VRAM_BANK: usize = 0x2000;

struct Item {
    label: std::ops::Range<usize>,
    end: usize,
}

/// The items after the version and snapshot header, or None if `raw` isn't
/// a complete Gambatte state.
fn items(raw: &[u8]) -> Option<(usize, Vec<Item>)> {
    let len24 = |at: usize| -> Option<usize> {
        let b = raw.get(at..at + 3)?;
        Some((b[0] as usize) << 16 | (b[1] as usize) << 8 | b[2] as usize)
    };
    if raw.first() != Some(&0) || raw.len() < 5 {
        return None;
    }
    let body = 5 + len24(2)?;
    let mut items = Vec::new();
    let mut at = body;
    while at < raw.len() {
        let nul = at + raw.get(at..)?.iter().position(|&b| b == 0)?;
        let end = nul + 4 + len24(nul + 1)?;
        if end > raw.len() || nul == at {
            return None;
        }
        items.push(Item { label: at..nul, end });
        at = end;
    }
    Some((body, items))
}

fn has(raw: &[u8], items: &[Item], label: &[u8]) -> bool {
    items.iter().any(|item| &raw[item.label.clone()] == label)
}

/// Whether `raw` is a Gambatte state saved before the Sachen items.
pub fn lacks_sachen(raw: &[u8]) -> bool {
    items(raw).is_some_and(|(_, items)| SACHEN.iter().all(|l| !has(raw, &items, l)))
}

/// Add the Sachen items, in label order, to an older state.
pub fn add_sachen(raw: &[u8]) -> Option<Vec<u8>> {
    let (body, items) = items(raw)?;
    if SACHEN.iter().any(|l| has(raw, &items, l)) {
        return None;
    }
    let mut out = raw[..body].to_vec();
    let mut pending = SACHEN.iter().peekable();
    let mut start = body;
    for item in &items {
        while let Some(label) = pending.next_if(|l: &&&[u8]| **l < &raw[item.label.clone()]) {
            out.extend_from_slice(label);
            out.extend_from_slice(&[0, 0, 0, 1, 0]);
        }
        out.extend_from_slice(&raw[start..item.end]);
        start = item.end;
    }
    for label in pending {
        out.extend_from_slice(label);
        out.extend_from_slice(&[0, 0, 0, 1, 0]);
    }
    Some(out)
}

/// Remove the Sachen items, for an older RetroArch Gambatte.
pub fn strip_sachen(raw: &[u8]) -> Option<Vec<u8>> {
    let (body, items) = items(raw)?;
    let mut out = raw[..body].to_vec();
    let mut start = body;
    for item in &items {
        if !SACHEN.contains(&&raw[item.label.clone()]) {
            out.extend_from_slice(&raw[start..item.end]);
        }
        start = item.end;
    }
    Some(out)
}

/// The layout from before December 2026: without its four items, and with
/// both VRAM banks (a Game Boy's second one is empty).
pub fn before_december(raw: &[u8]) -> Option<Vec<u8>> {
    let (body, items) = items(raw)?;
    let mut out = raw[..body].to_vec();
    for item in &items {
        let label = &raw[item.label.clone()];
        if DECEMBER.contains(&label) { continue; }
        let value = &raw[item.label.end + 4..item.end];
        if label == b"vram" && value.len() == VRAM_BANK {
            out.extend_from_slice(b"vram\0\0\x40\0");
            out.extend_from_slice(value);
            out.resize(out.len() + VRAM_BANK, 0);
        } else {
            out.extend_from_slice(&raw[item.label.start..item.end]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &[u8], value: &[u8]) -> Vec<u8> {
        let n = value.len();
        [label, &[0, (n >> 16) as u8, (n >> 8) as u8, n as u8], value].concat()
    }

    fn state(labels: &[&[u8]]) -> Vec<u8> {
        let mut raw = vec![0, 1, 0, 0, 0];
        for label in labels {
            raw.extend(item(label, if label.starts_with(b"schn") { &[0] } else { &[7, 7] }));
        }
        raw
    }

    #[test]
    fn an_older_state_gets_exactly_the_current_layout() {
        let old = state(&[b"cc" as &[u8], b"sp", b"sram"]);
        let new = state(&[b"cc" as &[u8], b"schnlct", b"schnomk", b"sp", b"sram"]);
        assert!(lacks_sachen(&old) && !lacks_sachen(&new));
        assert_eq!(add_sachen(&old).unwrap(), new);
        assert_eq!(new.len() - old.len(), 24);
        assert_eq!(strip_sachen(&new).unwrap(), old);
        assert_eq!(add_sachen(&new), None);
    }

    #[test]
    fn retroarch_gets_the_layout_from_before_december() {
        let of = |items: &[(&[u8], &[u8])]| items.iter()
            .fold(vec![0, 1, 0, 0, 0], |raw, (label, value)| [raw, item(label, value)].concat());
        let bank = [5u8; VRAM_BANK];
        let both = [bank, [0; VRAM_BANK]].concat();
        let new = of(&[(b"cc", &[1, 2]), (b"vram", &bank), (b"blittim", &[0; 4]), (b"blnklcd", &[1]),
            (b"fepace", &[9; 4]), (b"splchg", &[0xFE]), (b"sp", &[3])]);
        let old = of(&[(b"cc", &[1, 2]), (b"vram", &both), (b"sp", &[3])]);
        assert_eq!(before_december(&new).unwrap(), old);
        // An older state, or a Game Boy Color's two banks, stay as they are.
        assert_eq!(before_december(&old).unwrap(), old);
        assert_eq!(before_december(b"RASTATE"), None);
        if let (Ok(from), Ok(to)) = (std::env::var("ST_FROM"), std::env::var("ST_TO")) {
            std::fs::write(to, before_december(&std::fs::read(from).unwrap()).unwrap()).unwrap();
        }
    }

    #[test]
    fn anything_else_is_left_alone() {
        assert!(!lacks_sachen(b"RASTATE"));
        assert_eq!(add_sachen(&[1, 2, 3]), None);
        let mut cut = state(&[b"cc" as &[u8], b"sp"]);
        cut.pop();
        assert_eq!(add_sachen(&cut), None);
    }
}
