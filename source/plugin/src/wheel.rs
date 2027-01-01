//! The weapon wheel's vest spot. The game's script goes through every vest a character owns but stops at the first;
//! hats, masks and glasses may have several. Two small edits in the script's code (made and tried out by re/patch.py)
//! let the spot take each vest he owns: the wheel then lets the player choose, as with any other spot.

use crate::data::{read, write};
use crate::mods::{read_u32, read_u64};

include!("wheel_edits.rs");

/// Where the game keeps its loaded scripts (1.0.2.1).
const STORE: usize = 0x9DD_7BC8;
/// The script that fills the wheel, and the size of its code.
const SCRIPT: u32 = 0x17CA_1D94;
const CODE: u32 = 3_071_533;
const VERSION: u32 = 0x6F;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum State {
    /// The script isn't loaded.
    Away,
    /// The game's own code is there.
    Own,
    /// Ours.
    Edited,
    /// Neither: another version, or another mod changed the same place.
    Strange,
}

/// The code of a loaded script, known by its name's number and its size.
pub fn code_of(base: usize, script: u32, size: u32) -> Option<usize> {
    let store = base + STORE;
    let (count, stride) = (read_u32(store + 0x10)? as usize, read_u32(store + 0x40)? as usize);
    let slots = read_u64(store + 0x38)? as usize;
    if !(1..=65536).contains(&count) || !(8..=256).contains(&stride) {
        return None;
    }
    let all = read(slots, count * stride)?;
    all.chunks_exact(stride).find_map(|slot| {
        let program = u64::from_le_bytes(slot[..8].try_into().ok()?) as usize;
        if program < 0x1_0000 || read_u32(program + 0x10)? != script || read_u32(program + 0x18)? & 0xFFFF != VERSION {
            return None;
        }
        (read_u32(program + 0xF8)? == size).then_some(read_u64(program + 0xE8)? as usize)
    })
}

fn state(code: usize) -> State {
    let is = |ours: bool| EDITS.iter().all(|&(at, own, new)| read(code + at, own.len()).as_deref() == Some(if ours { new } else { own }));
    if is(true) {
        State::Edited
    } else if is(false) {
        State::Own
    } else {
        State::Strange
    }
}

/// Lets the vest spot have several vests (`on`), or puts the game's own code back. Answers what is there now.
/// Called from a script tick, so the game's scripts aren't running this code meanwhile.
pub fn set(base: usize, on: bool) -> State {
    let Some(code) = code_of(base, SCRIPT, CODE) else { return State::Away };
    let (from, to) = if on { (State::Own, State::Edited) } else { (State::Edited, State::Own) };
    if state(code) == from {
        let done = EDITS.iter().all(|&(at, own, new)| write(code + at, if on { new } else { own }));
        if !done || state(code) != to {
            // All or nothing.
            for &(at, own, _) in &EDITS {
                write(code + at, own);
            }
        }
    }
    state(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the game's own script, as it was saved from memory.
    #[test]
    fn goes_in_and_out_whole() {
        let Ok(mut script) = std::fs::read("../re/prog/17ca1d94.code") else { return };
        let own = script.clone();
        let mut program = vec![0u8; 0x180];
        program[0x10..0x14].copy_from_slice(&SCRIPT.to_le_bytes());
        program[0x18] = 0x6F;
        program[0xE8..0xF0].copy_from_slice(&(script.as_mut_ptr() as u64).to_le_bytes());
        program[0xF8..0xFC].copy_from_slice(&(script.len() as u32).to_le_bytes());
        let mut slots = vec![0u8; 56 * 5];
        slots[56 * 3..56 * 3 + 8].copy_from_slice(&(program.as_ptr() as u64).to_le_bytes());
        let mut store = vec![0u8; 0x80];
        store[0x10] = 5;
        store[0x40] = 56;
        store[0x38..0x40].copy_from_slice(&(slots.as_ptr() as u64).to_le_bytes());
        let base = (store.as_ptr() as usize).wrapping_sub(STORE);

        assert_eq!(set(base, false), State::Own);
        assert_eq!(set(base, true), State::Edited);
        assert_eq!(set(base, true), State::Edited);
        let changed: Vec<usize> = (0..own.len()).filter(|&i| own[i] != script[i]).collect();
        assert!(changed.iter().all(|i| (0x6EF0B..0x6EF96).contains(i) || (0x6EFF2..0x6EFF8).contains(i)) && changed.len() > 100);
        assert_eq!(set(base, false), State::Own);
        assert!(own == script);
        script[0x6EF10] ^= 1;
        assert_eq!(set(base, true), State::Strange);
        script[0x6EF10] ^= 1;
        assert!(own == script);
        program[0xF8] ^= 1;
        assert_eq!(set(base, true), State::Away);
    }
}
