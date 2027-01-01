//! Clothes off and back on through the game's own MetaPed code. Ported from Kerosene 0.9.2 (`src/metaped.cpp`;
//! MIT License, Copyright (c) 2026 ACDevkit and the Kerosene contributors; arcalone's approach in its issue #13).
//!
//! A ped's look is a list of MetaPed components, each in a category. The game's removal routine (`0x027AB720`)
//! takes a list of categories off the live ped and queues its rebuild; the dressing path (`0x0384FA70`'s steps)
//! builds a look inventory from the ped's own record and puts it on. Build 1.0.2.1 only: every routine's first bytes
//! are checked before anything is called.

use super::natives::{self, Guid};
use super::{read, read_u32, read_u64};

const RESOLVE: usize = 0x0526_E340;
const META: usize = 0x00FE_83B0;
const REMOVE: usize = 0x027A_B720;
const NEW_INVENTORY: usize = 0x01AD_8D40;
const ATTACH: usize = 0x01AD_8A60;
const FILL: usize = 0x0277_2770;
const BUILD: usize = 0x0279_93D0;
const BUILT: usize = 0x0384_FD20;
const COPY20: usize = 0x02FA_9450;
const FAILED: usize = 0x0279_9220;
const COPY4: usize = 0x013B_41F0;
const NOP: usize = 0x0000_4380;
const PED_POOL: usize = 0x0ABB_6918;
const ECS: usize = 0x9C;
const COUNT: usize = 0x160;
const BLOCKS: usize = 0x168;
const ENTRY: usize = 0x28;
const CATEGORY: usize = 0x54;
const MOST: u32 = 512;
const FLAGS: u8 = 0x1D;

const SIGNATURES: [(usize, &[u8]); 12] = [
    (RESOLVE, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8]),
    (META, &[0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00]),
    (
        REMOVE,
        &[
            0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x85, 0xC9, 0x74, 0x48, 0x83, 0x7A, 0x08, 0x00,
            0x48, 0x89, 0xD7, 0x74, 0x3F, 0x8B, 0xA9, 0x9C, 0x00, 0x00, 0x00,
        ],
    ),
    (NEW_INVENTORY, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE]),
    (ATTACH, &[0x41, 0xB0, 0x02, 0xE9, 0xA8, 0x03, 0x00, 0x00]),
    (FILL, &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA8]),
    (BUILD, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x98, 0x00, 0x00, 0x00, 0x89, 0xCE]),
    (
        BUILT,
        &[
            0x56, 0x57, 0x48, 0x83, 0xEC, 0x78, 0x44, 0x8B, 0x01, 0x49, 0x81, 0xF8, 0xFF, 0xFF, 0x01, 0x00, 0x0F, 0x84, 0xDA,
            0x00, 0x00, 0x00, 0x48, 0x8B, 0x15, 0xDB, 0x6B, 0x36, 0x07,
        ],
    ),
    (COPY20, &[0x48, 0x85, 0xC9, 0x74, 0x0E, 0x8B, 0x02, 0x89, 0x01]),
    (FAILED, &[0x8B, 0x09, 0xE9, 0x99, 0x92, 0xFD, 0xFF]),
    (COPY4, &[0x48, 0x85, 0xC9, 0x74, 0x04, 0x8B, 0x02, 0x89, 0x01, 0xC3]),
    (NOP, &[0xC3]),
];

/// Whether a function starts with a jump another mod's hook put there: jmp rel32, jmp [rip+0], mov rax, imm64; jmp rax.
pub fn hooked(now: &[u8]) -> bool {
    matches!(now, [0xE9, ..] | [0xFF, 0x25, 0, 0, 0, 0, ..] | [0x48, 0xB8, _, _, _, _, _, _, _, _, 0xFF, 0xE0, ..])
}

/// The routines that are not where 1.0.2.1 has them, and those another mod has hooked.
pub fn others(base: usize) -> (Vec<usize>, Vec<usize>) {
    let (mut wrong, mut jumps) = (Vec::new(), Vec::new());
    for &(rva, sig) in &SIGNATURES {
        if (0..sig.len()).all(|i| read::<1>(base + rva + i) == Some([sig[i]])) {
            continue;
        }
        (if read::<16>(base + rva).is_some_and(|b| hooked(&b)) { &mut jumps } else { &mut wrong }).push(rva);
    }
    (wrong, jumps)
}

/// Whether this image has every routine where 1.0.2.1 has it. One that another mod has hooked is called through its hook,
/// as the game itself calls it; most must still be untouched, to know the version by.
pub fn there(base: usize) -> bool {
    let (wrong, jumps) = others(base);
    wrong.is_empty() && jumps.len() <= SIGNATURES.len() / 2
}

#[repr(C)]
struct Slice {
    categories: *const u32,
    count: u32,
    reserved: u32,
}

#[repr(C)]
struct Delegate {
    context: usize,
    invoke: usize,
    copy: usize,
    destroy: usize,
}

#[repr(C, packed(4))]
struct BuiltContext {
    ped_handle: u32,
    inventory: u32,
    flag: u8,
    pad: [u8; 3],
    reference: [u32; 2],
}

/// The ped's object and its MetaPed object, looked up again each time (a ped can be rebuilt).
fn objects(ped: Guid) -> Result<(usize, usize), &'static str> {
    let base = natives::base();
    if !there(base) {
        return Err("Not this game version");
    }
    // SAFETY: checked above; the resolver takes the 16-byte reference, the MetaPed lookup its ECS id.
    unsafe {
        let resolve: unsafe extern "C" fn(*const Guid) -> usize = std::mem::transmute(base + RESOLVE);
        let object = resolve(&ped);
        let ecs = (object != 0).then(|| read_u32(object + ECS)).flatten().unwrap_or(0);
        let meta: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(base + META);
        let meta = if ecs != 0 { meta(ecs) } else { 0 };
        if object == 0 || meta == 0 {
            return Err("This person has no look the game can change");
        }
        Ok((object, meta))
    }
}

/// The categories of the components the ped wears now.
fn categories(meta: usize) -> Option<Vec<u32>> {
    let count = read_u32(meta + COUNT)?;
    if count > MOST {
        return None;
    }
    (0..count as usize)
        .map(|i| {
            let block = read_u64(meta + BLOCKS + (i / 3) * 8)? as usize;
            let def = read_u64(block + (i % 3) * ENTRY)? as usize;
            read_u32(def + CATEGORY)
        })
        .collect()
}

fn remove(object: usize, categories: &[u32]) {
    let slice = Slice { categories: categories.as_ptr(), count: categories.len() as u32, reserved: 0 };
    // SAFETY: [`there`] checked; called as the game calls it (no removed list, Kerosene's tested flags).
    unsafe {
        let remove: unsafe extern "C" fn(usize, *const Slice, usize, u8) = std::mem::transmute(natives::base() + REMOVE);
        remove(object, &slice, 0, FLAGS);
    }
}

/// The categories `ped` wears now.
pub fn worn_categories(ped: Guid) -> Result<Vec<u32>, &'static str> {
    let (_, meta) = objects(ped)?;
    categories(meta).ok_or("Its look can't be read")
}

/// Takes these categories off `ped` (those it wears).
pub fn take_off(ped: Guid, categories: &[u32]) -> Result<(), &'static str> {
    let (object, _) = objects(ped)?;
    if !categories.is_empty() {
        remove(object, categories);
    }
    Ok(())
}

/// Dresses `ped` in `pieces` as (item, style); style 0 is the item's own.
pub fn dress_in(ped: Guid, pieces: &[(u32, u32)]) -> Result<(), &'static str> {
    let base = natives::base();
    let (object, _) = objects(ped)?;
    let pool = read_u64(base + PED_POOL).filter(|p| *p != 0).ok_or("No ped pool")? as usize;
    let (Some(items), Some(size), Some(flags)) = (read_u64(pool), read_u32(pool + 8), read_u64(pool + 0x28)) else {
        return Err("No ped pool");
    };
    let (items, flags) = (items as usize, flags as usize);
    if items == 0 || size == 0 || flags == 0 || object < items {
        return Err("This person isn't in the ped pool");
    }
    let index = ((object - items) / size as usize) as u32 & 0x1FFFF;
    let handle = (read_u32(flags + index as usize * 4).unwrap_or(0) & 0xFFFE_0000) | index;
    // SAFETY: [`there`] checked every routine; each is called as the game's own dressing (0x0384FA70) calls it.
    unsafe {
        let new_inventory: unsafe extern "C" fn(*mut u32, *mut u8, u8) -> u64 = std::mem::transmute(base + NEW_INVENTORY);
        let mut inventory = u32::MAX;
        let mut created = 0u8;
        new_inventory(&mut inventory, &mut created, 2);
        if inventory & 0xFFFF == 0xFFFF {
            return Err("The game made no look for it");
        }
        let attach: unsafe extern "C" fn(usize, u32) -> u8 = std::mem::transmute(base + ATTACH);
        if attach(object, inventory) == 0 {
            return Err("The look wasn't tied to the person");
        }
        let fill: unsafe extern "C" fn(u32, usize, *const u32, u64, u64, u32) -> u64 = std::mem::transmute(base + FILL);
        if pieces.is_empty() {
            fill(inventory, object, std::ptr::null(), 0, 0, 0);
        }
        for &(piece, style) in pieces {
            let reference = [piece, style];
            fill(inventory, object, reference.as_ptr(), 0, 0, 0);
        }
        let built = BuiltContext { ped_handle: handle, inventory, flag: 0, pad: [0; 3], reference: [0; 2] };
        let failed = inventory;
        let on_built = Delegate { context: &raw const built as usize, invoke: base + BUILT, copy: base + COPY20, destroy: base + NOP };
        let on_failed =
            Delegate { context: &raw const failed as usize, invoke: base + FAILED, copy: base + COPY4, destroy: base + NOP };
        let build: unsafe extern "C" fn(u32, u8, *const Delegate, *const Delegate) -> u8 = std::mem::transmute(base + BUILD);
        if build(inventory, 1, &on_built, &on_failed) == 0 {
            return Err("The game didn't start dressing");
        }
    }
    tracing::info!("dressing started");
    Ok(())
}
