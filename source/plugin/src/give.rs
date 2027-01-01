//! Puts an item in an inventory with the game's own add-item call, the one its scripts use. What the call takes was read
//! from its code in 1.0.2.1 (handler 0x3E89270): a script structure, known by its type's number.

use crate::mods::natives::{self, native};

/// The number of the structure's type, which the call checks before it looks at the rest.
const TYPE: u64 = 0xD21B_3990_DF02_7728;
/// The reason the game's scripts give: DEFAULT.
const REASON: u32 = 0xE4DF_46D5;

/// The type as the call looks at it: only its number, at +0x10.
#[repr(C, align(16))]
struct Type([u64; 8]);

/// What to add. The words not named are left out (0), as the game's own code leaves them.
#[repr(C, align(16))]
struct Add {
    kind: *const Type,
    reason: u32,
    _a: [u32; 6],
    item: u32,
    amount: i32,
    parent: [u32; 4],
    slot: u32,
    _b: [u32; 2],
    more: u64,
    _d: [u64; 6],
}

fn request(kind: &Type, parent: [u64; 2], item: u32, slot: u32) -> Add {
    let parent = [parent[0] as u32, (parent[0] >> 32) as u32, parent[1] as u32, (parent[1] >> 32) as u32];
    Add { kind, reason: REASON, _a: [0; 6], item, amount: 1, parent, slot, _b: [0; 2], more: 0, _d: [0; 6] }
}

/// What the call answers when it won't take the request at all: read from where the call itself has it.
pub fn refused() -> Option<i32> {
    crate::mods::read_u32(natives::base() + 0xAB3_CD80).map(|v| v as i32)
}

/// Asks for one `item` in `slot` under the record `parent`; the game's number for the request.
pub fn give(inventory: i32, parent: [u64; 2], item: u32, slot: u32) -> i32 {
    let mut kind = Type([0; 8]);
    kind.0[2] = TYPE;
    let mut add = request(&kind, parent, item, slot);
    native!(natives::INVENTORY_ADD_ITEM, inventory, (&raw mut add).cast::<u64>())
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn the_request_is_laid_out_as_the_call_reads_it() {
        assert_eq!((offset_of!(Add, kind), offset_of!(Add, reason), offset_of!(Add, item)), (0, 0x08, 0x24));
        assert_eq!((offset_of!(Add, amount), offset_of!(Add, parent), offset_of!(Add, slot)), (0x28, 0x2C, 0x3C));
        assert_eq!((offset_of!(Add, _b), offset_of!(Add, more)), (0x40, 0x48));
        let add = request(&Type([0; 8]), [0x2222_2222_1111_1111, 0x4444_4444_3333_3333], 5, 6);
        assert_eq!((add.parent, add.item, add.slot, add.amount), ([0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444], 5, 6, 1));
    }
}
