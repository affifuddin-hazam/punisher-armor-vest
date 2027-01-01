//! The armour that goes with a vest (1.0.2.1). What a character has left is kept apart from his vests: on his body
//! while he wears one, else in a record of his. The item wheel shows no vest while that record is empty, and at zero
//! the game uses a vest up: a script takes the first one he has on him, whichever he wears.

use crate::data::{read, write};
use crate::mods::natives::{self, Guid, native};
use crate::mods::{read_u32, read_u64};
use crate::wheel::code_of;

/// The part of the body a vest covers.
const TORSO: i32 = 1;
/// A new vest's armour.
pub const NEW: f32 = 150.0;
/// What an armour that is used up is kept at: enough for the vest to stay, no protection to speak of.
pub const SPENT: f32 = 1.0;

/// The characters' records: where the list is, how long it is; a record's size, its armour (six parts of 24 bytes: left,
/// most, two words) and whether that counts.
const LIST: usize = 0x78A_BA10;
const COUNT: usize = 0x78A_BA18;
const RECORD: usize = 0x948;
const ARMOUR: usize = 0x850;
const PART: usize = 24;
const COUNTS: usize = 0x8E0;

/// The script that uses a vest up, its code's size, and the change: "is there armour left?" leaves either way.
const SCRIPT: u32 = 0x08D1_7348;
const CODE: u32 = 10_298_695;
const ASK: usize = 0x2B_7BB3;
const OWN: [u8; 6] = [119, 186, 219, 148, 167, 182];
const KEEP: [u8; 6] = [119, 186, 17, 148, 167, 182];

/// The armour left in the vest he wears.
pub fn worn(ped: Guid) -> f32 {
    native!(natives::ARMOUR_ON_PART, ped, TORSO)
}

/// The armour kept for when he puts a vest on.
pub fn stored(ped: Guid) -> f32 {
    native!(natives::STORED_ARMOUR_ON_PART, ped, TORSO)
}

/// Raises the armour in the vest he wears to `to` if it is below; what it was then. Below zero: he wears none.
pub fn raise(ped: Guid, to: f32) -> Option<f32> {
    let was = worn(ped);
    (0.0..to).contains(&was).then(|| {
        let () = native!(natives::SET_ARMOUR_ON_PART, ped, to, TORSO);
        was
    })
}

/// Keeps `left` for the character's next vest. False: his record isn't there.
pub fn store(base: usize, character: u32, left: f32) -> bool {
    let (Some(list), Some(count)) = (read_u64(base + LIST), read_u32(base + COUNT)) else { return false };
    let Some(at) = (0..(count & 0xFFFF).min(64) as usize)
        .map(|i| (list as usize).wrapping_add(i * RECORD))
        .find(|&at| read_u32(at) == Some(character))
    else {
        return false;
    };
    let mut both = [0u8; 8];
    both[..4].copy_from_slice(&left.to_le_bytes());
    both[4..].copy_from_slice(&NEW.to_le_bytes());
    // It counts only once it is there. The rest of an empty record is zero: the game clears it that way.
    read(at + COUNTS, 1).is_some_and(|c| c[0] <= 1) && write(at + ARMOUR + TORSO as usize * PART, &both) && write(at + COUNTS, &[1])
}

/// Whether the game may use up a vest: `keep` while he wears the skull vest. Answers whether it is so now; None: the
/// script isn't there, or isn't the one we know.
pub fn keep(base: usize, keep: bool) -> Option<bool> {
    let at = code_of(base, SCRIPT, CODE)? + ASK;
    let now = read(at, OWN.len())?;
    if now != OWN && now != KEEP {
        return None;
    }
    // The two differ in one byte, so it is never half done.
    let differs = OWN.iter().zip(KEEP).position(|(a, b)| *a != b)?;
    write(at + differs, &[if keep { KEEP } else { OWN }[differs]]);
    Some(read(at, OWN.len())? == KEEP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_byte_of_the_script_changes() {
        assert_eq!(OWN.iter().zip(KEEP).filter(|(a, b)| **a != *b).count(), 1);
        let Ok(script) = std::fs::read("../re/prog/08d17348.code") else { return };
        assert_eq!((script.len(), &script[ASK..ASK + 6]), (CODE as usize, &OWN[..]));
    }

    #[test]
    fn armour_goes_into_the_right_record_only() {
        let mut list = vec![0x77u8; RECORD * 2];
        list[..4].copy_from_slice(&0x072B_3FF4u32.to_le_bytes());
        list[RECORD..RECORD + 4].copy_from_slice(&0xD058_819Fu32.to_le_bytes());
        list[COUNTS] = 0;
        let mut head = [0u64; 2];
        head[0] = list.as_ptr() as u64;
        head[1] = 0xABCD_0002;
        let base = (head.as_ptr() as usize).wrapping_sub(LIST);
        let was = list.clone();
        assert!(!store(base, 0x1234, 5.0));
        assert!(store(base, 0x072B_3FF4, NEW));
        let f = |at: usize| f32::from_le_bytes(list[at..at + 4].try_into().unwrap());
        assert_eq!((f(ARMOUR + PART), f(ARMOUR + PART + 4), list[COUNTS]), (150.0, 150.0, 1));
        let changed: Vec<usize> = (0..list.len()).filter(|&i| list[i] != was[i]).collect();
        assert!(changed.iter().all(|i| (ARMOUR + PART..ARMOUR + PART + 8).contains(i) || *i == COUNTS));
        // A flag that is neither yes nor no: not the record we know.
        list[RECORD + COUNTS] = 0x77;
        assert!(!store(base, 0xD058_819F, NEW));
    }
}
