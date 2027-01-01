//! What vests Jason has, and dressing him in one: his inventory and the live look.
//! The inventory's layout is from Kerosene 0.9.2 (`src/wardrobe.cpp`; MIT License, Copyright (c) 2026 ACDevkit and the
//! Kerosene contributors).

use crate::mods::natives::{self, Guid, native};
use crate::mods::{metaped, read, read_u32, read_u64};
use crate::{data, vh};

const CHARACTER_ITEM: u32 = 0x4F31_C2D3;
const WARDROBE_ITEM: u32 = 0x350B_CC77;
const WARDROBE_SLOT: u32 = 0x3DAB_BFA7;
/// Where the vests he has on him are; the others are in a locker.
pub const ARMOUR_ON_HIM: u32 = 0x9FD1_3851;
const MALE_BODY: u32 = 0x28B9_713F;
const FEMALE_BODY: u32 = 0xF318_83A7;
pub const JASON: u32 = 0x072B_3FF4;
const LUCIA: u32 = 0xD058_819F;
/// The most inventory records read at once, and under one of them. 1.0.2 gave up at 6,000, and silently left out all
/// but 4,096 under one: every piece of clothing the game has is 6,300, and Jason and Lucia each have a wardrobe.
const INVENTORY_MOST: usize = 30_000;
/// The other body armour of the game's wardrobe, besides [`data::VESTS`].
const OTHER_ARMOUR: [u32; 6] = [0xAA9D_ECEF, 0x4F08_B5C2, 0x5C53_5057, 0x39FC_8BAA, 0xC072_29A3, 0x6EF3_077F];

/// INVENTORY_GET_INVENTORY_ITEM's record: +0x00 GUID, +0x10 item, +0x14 parent GUID, +0x24 slot, +0x28 worn, +0x38 children.
#[repr(C, align(16))]
pub(crate) struct Record([u64; 16]);

impl Record {
    fn new() -> Record {
        Record([0; 16])
    }
    #[cfg(test)]
    pub(crate) fn words(&self) -> &[u64; 16] {
        &self.0
    }
    fn u32_at(&self, at: usize) -> u32 {
        let bytes: &[u8; 128] = unsafe { &*(&raw const self.0).cast() };
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }
    fn guid(&self) -> [u64; 2] {
        [self.0[0], self.0[1]]
    }
    fn item(&self) -> u32 {
        self.u32_at(0x10)
    }
    fn worn(&self) -> bool {
        self.u32_at(0x28) & 0xFF != 0
    }
    fn children(&self) -> u32 {
        self.u32_at(0x38)
    }
    fn parent(&self) -> Option<[u64; 2]> {
        let p = [self.u32_at(0x14), self.u32_at(0x18), self.u32_at(0x1C), self.u32_at(0x20)];
        (p != [0; 4]).then(|| [u64::from(p[0]) | u64::from(p[1]) << 32, u64::from(p[2]) | u64::from(p[3]) << 32])
    }
}

/// A 32-byte GUID buffer, as the natives take one.
fn guid_buffer(guid: [u64; 2]) -> [u64; 4] {
    [guid[0], guid[1], 0, 0]
}

fn record(inventory: i32, guid: [u64; 2]) -> Option<Record> {
    let mut g = guid_buffer(guid);
    let mut out = Record::new();
    let ok: bool = native!(natives::INVENTORY_ITEM, inventory, g.as_mut_ptr(), out.0.as_mut_ptr(), false);
    ok.then_some(out)
}

fn child(inventory: i32, guid: [u64; 2], index: u32) -> Option<Record> {
    let mut g = guid_buffer(guid);
    let mut out = Record::new();
    let ok: bool = native!(natives::INVENTORY_ITEM_CHILD, inventory, g.as_mut_ptr(), index as i32, out.0.as_mut_ptr());
    ok.then_some(out)
}

/// Whether `ped`, who you play, is Jason (else Lucia). The game doesn't always name the character: then the man is he.
pub fn is_jason(ped: Guid) -> bool {
    let character: u32 = native!(natives::PERSCHAR_HASH_OF_PED, ped);
    let male: bool = native!(natives::IS_PED_MALE, ped);
    let jason = jason_by(character, male);
    // Told once each time it changes, not every time it's asked.
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now = 1 << 63 | u64::from(jason) << 62 | u64::from(male) << 32 | u64::from(character);
    if LAST.swap(now, std::sync::atomic::Ordering::Relaxed) != now && !jason {
        tracing::info!(character = format_args!("{character:#x}"), male, "not Jason");
    }
    jason
}

fn jason_by(character: u32, male: bool) -> bool {
    match character {
        JASON => true,
        LUCIA => false,
        _ => male,
    }
}

fn is_vest(item: u32) -> bool {
    data::VESTS.iter().any(|v| v.0 == item)
}

fn is_armour(item: u32) -> bool {
    is_vest(item) || OTHER_ARMOUR.contains(&item)
}

pub fn wait(ms: u32) {
    if let Some(hook) = vh::get() {
        (hook.wait)(ms);
    }
}

/// Why it can't be told what he owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    NoInventory,
    NoWardrobe,
    NoRoot,
    /// More than is looked through: how many were seen by then.
    TooMany(usize),
}

/// What was read of his inventory.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Owns {
    /// His vests: item, slot, marked worn.
    pub vests: Vec<(u32, u32, bool)>,
    /// How many records there are, and how many the game named but didn't give.
    pub records: usize,
    pub skipped: usize,
}

impl Owns {
    pub fn on_him(&self, item: u32) -> bool {
        self.vests.iter().any(|v| v.0 == item && v.1 == ARMOUR_ON_HIM)
    }
    pub fn count(&self, item: u32) -> usize {
        self.vests.iter().filter(|v| v.0 == item).count()
    }
}

/// Every record from `top` down, each asked of `child` (the GUID it is under, its number there). All of them or an
/// error: what is left out could be a vest.
fn walk(top: Record, most: usize, mut child: impl FnMut([u64; 2], u32) -> Option<Record>) -> Result<Owns, Unread> {
    let mut seen = std::collections::HashSet::new();
    let mut owns = Owns::default();
    let mut todo = vec![(top, 0)];
    while let Some((r, depth)) = todo.pop() {
        if !seen.insert(r.guid()) {
            continue;
        }
        if is_vest(r.item()) {
            owns.vests.push((r.item(), r.u32_at(0x24), r.worn()));
        }
        if depth >= 6 {
            continue;
        }
        for i in 0..r.children() {
            match child(r.guid(), i) {
                Some(c) => todo.push((c, depth + 1)),
                // Not a number of records at all.
                None if i == 0 && r.children() as usize > most => {
                    owns.skipped += 1;
                    break;
                }
                None => owns.skipped += 1,
            }
            if seen.len() + todo.len() > most || i as usize >= most {
                return Err(Unread::TooMany(seen.len() + todo.len()));
            }
        }
    }
    owns.records = seen.len();
    owns.vests.sort();
    Ok(owns)
}

/// The vests in Jason's inventory, all of it looked through.
pub fn own_vests(ped: Guid) -> Result<Owns, Unread> {
    let inventory: i32 = native!(natives::INVENTORY_ID_OF_PED, ped);
    if inventory == -1 {
        return Err(Unread::NoInventory);
    }
    let mut zero = [0u64; 4];
    let mut found = [0u64; 4];
    let ok: bool =
        native!(natives::INVENTORY_GUID_FROM_ITEM, inventory, zero.as_mut_ptr(), WARDROBE_ITEM, WARDROBE_SLOT, found.as_mut_ptr());
    if !ok {
        return Err(Unread::NoWardrobe);
    }
    let mut root = [found[0], found[1]];
    for _ in 0..8 {
        match record(inventory, root).and_then(|r| r.parent()) {
            Some(up) => root = up,
            None => break,
        }
    }
    let top = record(inventory, root).ok_or(Unread::NoRoot)?;
    walk(top, INVENTORY_MOST, |guid, i| child(inventory, guid, i))
}

/// Jason's inventory, his wardrobe in it and what he wears from it, body and body armour left out.
fn wardrobe(ped: Guid) -> Result<(i32, [u64; 2], Vec<u32>), String> {
    let inventory: i32 = native!(natives::INVENTORY_ID_OF_PED, ped);
    let mut zero = [0u64; 4];
    let mut found = [0u64; 4];
    let ok: bool =
        native!(natives::INVENTORY_GUID_FROM_ITEM, inventory, zero.as_mut_ptr(), WARDROBE_ITEM, WARDROBE_SLOT, found.as_mut_ptr());
    if inventory == -1 || !ok {
        return Err("Jason's wardrobe can't be read".into());
    }
    let mut root = [found[0], found[1]];
    for _ in 0..8 {
        match record(inventory, root).and_then(|r| r.parent()) {
            Some(up) => root = up,
            None => break,
        }
    }
    let top = record(inventory, root).ok_or("Jason's wardrobe can't be read")?;
    for i in 0..top.children().min(64) {
        let Some(character) = child(inventory, root, i).filter(|c| c.item() == CHARACTER_ITEM) else { continue };
        for j in 0..character.children().min(256) {
            let Some(wardrobe) = child(inventory, character.guid(), j).filter(|w| w.item() == WARDROBE_ITEM) else { continue };
            let (mut worn, mut male) = (Vec::new(), false);
            for n in 0..wardrobe.children().min(INVENTORY_MOST as u32) {
                let Some(e) = child(inventory, wardrobe.guid(), n) else { continue };
                match e.item() {
                    MALE_BODY => male = true,
                    FEMALE_BODY => {}
                    item if e.worn() && !is_armour(item) && !worn.contains(&item) => worn.push(item),
                    _ => {}
                }
            }
            if male {
                return Ok((inventory, wardrobe.guid(), worn));
            }
        }
    }
    Err("Jason's wardrobe can't be read".into())
}

/// Puts one vest `item` in Jason's wardrobe, where the ones he has on him are, not worn; the game's number for the request.
pub fn add_vest(ped: Guid, item: u32) -> Result<i32, String> {
    let (inventory, wardrobe, _) = wardrobe(ped)?;
    // His own vest's record, if he has one, says where they belong.
    let count = record(inventory, wardrobe).map_or(0, |w| w.children().min(INVENTORY_MOST as u32));
    let beside = (0..count).filter_map(|n| child(inventory, wardrobe, n)).find(|e| is_vest(e.item()) && e.u32_at(0x24) == ARMOUR_ON_HIM);
    let parent = beside.as_ref().and_then(Record::parent).unwrap_or(wardrobe);
    tracing::info!(inventory, same = parent == wardrobe, beside = beside.is_some(), "adding {item:08X}");
    Ok(crate::give::give(inventory, parent, item, ARMOUR_ON_HIM))
}

/// The outfit request of an id: its first bytes are checked before it is called.
const OUTFIT_OF: (usize, [u8; 20]) =
    (0x277_2490, [0x0F, 0xB7, 0xC1, 0x3B, 0x05, 0x3B, 0x10, 0x13, 0x05, 0x73, 0x21, 0xC1, 0xE0, 0x07, 0x48, 0x8D, 0x15, 0x2B, 0x10, 0x13]);

/// What the game says he wears now: (item, style).
fn worn_look(ped: Guid) -> Vec<(u32, u32)> {
    let base = natives::base();
    if read::<20>(base + OUTFIT_OF.0) != Some(OUTFIT_OF.1) {
        return Vec::new();
    }
    let id: i32 = native!(natives::OUTFIT_NEW);
    if id as i16 == -1 {
        return Vec::new();
    }
    let taken: bool = native!(natives::OUTFIT_TAKE_WORN, ped, id);
    let look = || {
        // SAFETY: checked above; it only looks the id up in its table and gives 0 past its end.
        let at = unsafe {
            let of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(base + OUTFIT_OF.0);
            of(id as u32)
        };
        let count = (at != 0).then(|| read_u32(at + 0x4C)).flatten()?.min(256) as usize;
        let list = read_u64(at + 0x50)? as usize;
        (0..count).map(|i| read_u64(list + i * 8).map(|p| (p as u32, (p >> 32) as u32))).collect::<Option<Vec<_>>>()
    };
    let look = if taken { look().unwrap_or_default() } else { Vec::new() };
    let () = native!(natives::OUTFIT_FREE, id);
    look
}

fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        h = h.wrapping_add(u32::from(b));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The armour pieces on the live body.
fn armour_on_body(ped: Guid) -> Vec<u32> {
    let parts: Vec<u32> = ["armortorso", "armorarm", "armorleg"]
        .iter()
        .flat_map(|p| ["", "alt", "proxy"].map(|pre| joaat(&format!("{pre}{p}"))))
        .collect();
    metaped::worn_categories(ped).unwrap_or_default().into_iter().filter(|c| parts.contains(c)).collect()
}

fn armour_off_body(ped: Guid) -> Result<(), String> {
    for _ in 0..3 {
        let on = armour_on_body(ped);
        if on.is_empty() {
            return Ok(());
        }
        metaped::take_off(ped, &on)?;
        wait(300);
    }
    if armour_on_body(ped).is_empty() { Ok(()) } else { Err("The vest didn't come off".into()) }
}

/// Whether he has `item` on him: one question to the game, not a walk through all he owns. None: can't tell now.
pub fn has_on_him(ped: Guid, item: u32) -> Option<bool> {
    let inventory: i32 = native!(natives::INVENTORY_ID_OF_PED, ped);
    if inventory == -1 {
        return None;
    }
    on_him(item, |item, slot| {
        let (mut zero, mut found) = ([0u64; 4], [0u64; 4]);
        native!(natives::INVENTORY_GUID_FROM_ITEM, inventory, zero.as_mut_ptr(), item, slot, found.as_mut_ptr())
    })
}

/// A yes is a yes; a no only counts when the game finds his wardrobe.
fn on_him(item: u32, find: impl Fn(u32, u32) -> bool) -> Option<bool> {
    if find(item, ARMOUR_ON_HIM) { Some(true) } else { find(WARDROBE_ITEM, WARDROBE_SLOT).then_some(false) }
}

/// The body armour he wears now.
pub fn worn_armour(ped: Guid) -> Vec<u32> {
    worn_look(ped).into_iter().map(|l| l.0).filter(|&i| is_armour(i)).collect()
}

/// Puts the vest `item` on Jason in place of the one he wears; his other clothes stay on, in the shape they are.
fn dress(ped: Guid, item: u32) -> Result<(), String> {
    let (_, _, clothes) = wardrobe(ped)?;
    let look = worn_look(ped);
    // A mission outfit would win over the wardrobe the next time the game dresses him.
    let outfit: u32 = native!(natives::GET_PERSCHAR_OUTFIT, JASON);
    if outfit != 0 {
        let () = native!(natives::SET_PERSCHAR_OUTFIT, JASON, 0u32);
    }
    armour_off_body(ped)?;
    let style = |item: u32| look.iter().find(|l| l.0 == item).map_or(0, |l| l.1);
    let mut pieces: Vec<(u32, u32)> = clothes.into_iter().map(|i| (i, style(i))).collect();
    pieces.push((item, look.iter().find(|l| is_armour(l.0)).map_or(0, |l| l.1)));
    tracing::info!(pieces = pieces.len(), "dressing");
    metaped::dress_in(ped, &pieces).map_err(Into::into)
}

/// After loading in: he already wears the vest that has just become the skull vest, so it is put on again.
pub fn refresh(ped: Guid, item: u32) -> Result<bool, String> {
    if armour_on_body(ped).is_empty() {
        return Ok(false);
    }
    let owns = own_vests(ped).map_err(|why| format!("what he owns can't be read: {why:?}"))?;
    if !owns.vests.iter().any(|v| v.0 == item && v.2) {
        return Ok(false);
    }
    dress(ped, item).map(|()| true)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use super::*;

    const SKULL: u32 = data::SKULL_VEST;
    const LOCKER: u32 = 0x1D9B_C810;
    const SHIRT: u32 = 0x1111_1111;

    /// A pretend inventory: each record by its number, and what is under it.
    #[derive(Default)]
    pub(crate) struct Pretend {
        pub(crate) records: Vec<(u32, u32, bool)>,
        above: Vec<Option<u64>>,
        under: HashMap<u64, Vec<u64>>,
        /// These the game names but doesn't give.
        lost: Vec<u64>,
    }

    impl Pretend {
        /// The root, a character and his wardrobe (2).
        pub(crate) fn new() -> Pretend {
            let mut p = Pretend::default();
            p.put(None, 0, 0);
            p.put(Some(0), CHARACTER_ITEM, 1);
            p.put(Some(1), WARDROBE_ITEM, WARDROBE_SLOT);
            p
        }
        pub(crate) fn put(&mut self, under: Option<u64>, item: u32, slot: u32) -> u64 {
            let n = self.records.len() as u64;
            self.records.push((item, slot, false));
            self.above.push(under);
            if let Some(u) = under {
                self.under.entry(u).or_default().push(n);
            }
            n
        }
        pub(crate) fn clothes(mut self, under: u64, count: usize) -> Pretend {
            (0..count).for_each(|_| _ = self.put(Some(under), SHIRT, 5));
            self
        }
        pub(crate) fn with(mut self, under: u64, item: u32, slot: u32) -> Pretend {
            self.put(Some(under), item, slot);
            self
        }
        pub(crate) fn get(&self, n: u64) -> Record {
            let (item, slot, worn) = self.records[n as usize];
            let mut r = Record::new();
            r.0[0] = n + 1;
            // Under which: that one's GUID, from +0x14.
            r.0[2] = u64::from(item) | self.above[n as usize].map_or(0, |u| u + 1) << 32;
            r.0[4] = u64::from(slot) << 32;
            r.0[5] = u64::from(worn);
            r.0[7] = self.under.get(&n).map_or(0, Vec::len) as u64;
            r
        }
        pub(crate) fn child(&self, guid: [u64; 2], i: u32) -> Option<Record> {
            let n = *self.under.get(&(guid[0] - 1))?.get(i as usize)?;
            (!self.lost.contains(&n)).then(|| self.get(n))
        }
        fn read(&self, most: usize) -> Result<Owns, Unread> {
            walk(self.get(0), most, |g, i| self.child(g, i))
        }
        /// As 1.0.2 read it.
        fn read_as_before(&self) -> Option<Vec<(u32, u32, bool)>> {
            let mut out = HashMap::new();
            let mut todo = vec![(self.get(0), 0)];
            while let Some((r, depth)) = todo.pop() {
                if out.len() >= 6000 {
                    break;
                }
                if out.insert(r.guid(), (r.item(), r.u32_at(0x24), r.worn())).is_some() || depth >= 6 {
                    continue;
                }
                todo.extend((0..r.children().min(4096)).filter_map(|i| self.child(r.guid(), i)).map(|c| (c, depth + 1)));
            }
            let mut v: Vec<_> = out.values().filter(|r| is_vest(r.0)).copied().collect();
            v.sort();
            (!out.is_empty() && out.len() < 6000).then_some(v)
        }
    }

    #[test]
    fn a_normal_inventory_reads_as_before() {
        let mut p = Pretend::new().clothes(2, 300).with(2, 0x63EE_BFA8, ARMOUR_ON_HIM).with(2, SKULL, ARMOUR_ON_HIM).with(1, 0x63EE_BFA8, LOCKER);
        p.records[303].2 = true;
        let owns = p.read(INVENTORY_MOST).unwrap();
        assert_eq!(Some(&owns.vests), p.read_as_before().as_ref());
        assert_eq!((owns.records, owns.skipped, owns.on_him(SKULL), owns.count(0x63EE_BFA8)), (306, 0, true, 2));
        assert!(owns.vests.contains(&(0x63EE_BFA8, ARMOUR_ON_HIM, true)));
    }

    #[test]
    fn every_piece_of_clothing_there_is_can_be_read() {
        // Issue 2: a wardrobe for Jason and one for Lucia, both full.
        let mut p = Pretend::new().clothes(2, 3800).with(2, SKULL, ARMOUR_ON_HIM);
        let lucia = p.put(Some(0), CHARACTER_ITEM, 2);
        let hers = p.put(Some(lucia), WARDROBE_ITEM, WARDROBE_SLOT);
        let p = p.clothes(hers, 3920);
        assert_eq!(p.read_as_before(), None);
        let owns = p.read(INVENTORY_MOST).unwrap();
        assert_eq!((owns.records, owns.on_him(SKULL)), (7726, true));
        assert_eq!(p.read(6000), Err(Unread::TooMany(6001)));
    }

    #[test]
    fn a_vest_at_the_end_of_a_long_wardrobe_is_seen() {
        let p = Pretend::new().clothes(2, 5000).with(2, SKULL, ARMOUR_ON_HIM);
        // 1.0.2 said he had none, and would have given him another at every load.
        assert_eq!(p.read_as_before(), Some(vec![]));
        assert!(p.read(INVENTORY_MOST).unwrap().on_him(SKULL));
        // Both wardrobes with all there is, and more besides.
        let p = Pretend::new().clothes(1, 9000).clothes(2, 12_600).with(2, SKULL, LOCKER);
        assert_eq!(p.read(INVENTORY_MOST).unwrap().vests, [(SKULL, LOCKER, false)]);
    }

    #[test]
    fn what_is_left_out_is_told() {
        let mut p = Pretend::new().clothes(2, 50).with(2, SKULL, ARMOUR_ON_HIM);
        p.lost = vec![7, 9];
        let owns = p.read(INVENTORY_MOST).unwrap();
        assert_eq!((owns.records, owns.skipped, owns.on_him(SKULL)), (52, 2, true));
        assert!(matches!(Pretend::new().clothes(2, 40_000).read(INVENTORY_MOST), Err(Unread::TooMany(_))));
        // A number of records that is none.
        let odd = walk(p.get(2), 100, |g, i| if g[0] == 3 { p.child(g, i) } else { None });
        assert_eq!(odd.map(|o| o.skipped), Ok(2));
        let mut wild = p.get(5);
        wild.0[7] = u64::from(u32::MAX);
        assert_eq!(walk(wild, 100, |_, _| None), Ok(Owns { vests: vec![], records: 1, skipped: 1 }));
    }

    #[test]
    fn a_ring_of_records_ends() {
        let mut p = Pretend::new().with(2, SKULL, ARMOUR_ON_HIM);
        p.under.entry(3).or_default().push(1);
        let owns = p.read(INVENTORY_MOST).unwrap();
        assert_eq!((owns.records, owns.count(SKULL)), (4, 1));
    }

    #[test]
    fn whether_it_is_on_him_is_one_question() {
        assert_eq!(on_him(SKULL, |i, s| (i, s) == (SKULL, ARMOUR_ON_HIM)), Some(true));
        assert_eq!(on_him(SKULL, |i, _| i == WARDROBE_ITEM), Some(false));
        assert_eq!(on_him(SKULL, |_, _| false), None);
    }

    #[test]
    fn jason_is_known_with_and_without_his_name() {
        use super::{JASON, LUCIA, jason_by};
        assert!(jason_by(JASON, false) && jason_by(0, true) && jason_by(0x1234, true));
        assert!(!jason_by(LUCIA, true) && !jason_by(0, false));
    }

    #[test]
    fn hashes_as_the_game_does() {
        assert_eq!(super::joaat("giletlifevest_mr1_000_regular_c_full_ws00"), 0x61C1_50C5);
    }
}
