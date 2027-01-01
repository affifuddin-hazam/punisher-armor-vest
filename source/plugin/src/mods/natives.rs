//! The title's own script functions ("natives"), called in its process: each
//! by its 64-bit hash and where its handler is in `game_scarlett_master.exe`
//! 1.0.2.1. The hash is read out of the handler's code before the first call,
//! so a handler that is not the one meant is never called.
//!
//! The hashes, the call's layout and what the natives do are from gta6master
//! (MIT License, Copyright (c) 2026 gta6master contributors); the density
//! natives were found in the title's code here (2026-12-05).

use std::sync::OnceLock;

/// A native: its hash, and its handler's offset in the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Native(pub u64, pub usize);

macro_rules! natives {
    ($($name:ident = $hash:literal, $at:literal;)*) => {
        $(pub const $name: Native = Native($hash, $at);)*
        pub const ALL: &[(&str, Native)] = &[$((stringify!($name), $name)),*];
    };
}

natives! {
    GET_PLAYER_PED = 0x2DFE46C8D8A0DAA1, 0x45013E0;
    DOES_ENTITY_EXIST = 0xD1F0E9882BD42914, 0x3C07510;
    IS_ENTITY_DEAD = 0x18AFB44582A4E077, 0x3C0DDB0;
    INVENTORY_ID_OF_PED = 0x5C09919CEC2DCB5D, 0x3E8A2D0;
    INVENTORY_GUID_FROM_ITEM = 0xE7A37576779202C1, 0x3E8A200;
    INVENTORY_ITEM = 0x3B546F7668FF1710, 0x3E8A4B0;
    INVENTORY_ADD_ITEM = 0x89A26B655BE4EE2C, 0x3E89270;
    INVENTORY_ITEM_CHILD = 0xD4C7C4BB3265B7A0, 0x3E8A3F0;
    PERSCHAR_HASH_OF_PED = 0xE14D40F7F7B2B95D, 0x4BCDE10;
    IS_PED_MALE = 0x8B7745B99260A055, 0x4BD10A0;
    GET_PERSCHAR_OUTFIT = 0x8213FCAC2369AA2B, 0x4BCDFE0;
    SET_PERSCHAR_OUTFIT = 0x12E2F421D207632D, 0x4BDAE40;
    GET_IS_LOADING_SCREEN_ACTIVE = 0x6F9A64F38E2B40A7, 0x3CCE040;
    IS_SCREEN_FADED_IN = 0x0430B50DC8065BD9, 0x3CD48C0;
    IS_PLAYER_PLAYING = 0x93551A734004CA67, 0x4503310;
    OUTFIT_NEW = 0xF3C87E2F9F2FF6B1, 0x3E8F4A0;
    OUTFIT_TAKE_WORN = 0xB50C7619AE6B8700, 0x3E83710;
    OUTFIT_FREE = 0x8D7FC24751107432, 0x3E8EE50;
    ARMOUR_ON_PART = 0x8A0D044446E8FB87, 0x4BCB960;
    STORED_ARMOUR_ON_PART = 0xF377EDDFD1720842, 0x4BCEA30;
    SET_ARMOUR_ON_PART = 0xC3357AF4A6E5DEC9, 0x4BD79E0;
}

/// What names an entity to the scripts; zero: none.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Guid {
    pub low: u64,
    pub high: u64,
}

impl Guid {
    pub fn some(self) -> Option<Guid> {
        (self != Guid::default()).then_some(self)
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Vec3 {
    pub fn new(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z, w: 0.0 }
    }

    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn far(self, o: Vec3) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt()
    }
}

const ARGUMENTS: usize = 32;

/// What a handler is called with.
#[repr(C, align(16))]
pub struct Call {
    arguments: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: u32,
    aligned: u64,
    slots: [u64; ARGUMENTS],
    out: [u64; 4],
}

/// An argument: the 8-byte slots it takes (the rest of a slot is zero).
pub trait Argument {
    fn put(self, to: &mut Vec<u64>);
}

macro_rules! one_slot {
    ($($t:ty => |$v:ident| $as:expr;)*) => {
        $(impl Argument for $t {
            fn put(self, to: &mut Vec<u64>) {
                let $v = self;
                to.push($as);
            }
        })*
    };
}
one_slot! {
    bool => |v| u64::from(v);
    i32 => |v| u64::from(v as u32);
    u32 => |v| u64::from(v);
    u64 => |v| v;
    f32 => |v| u64::from(v.to_bits());
    *mut f32 => |v| v as u64;
    *mut u32 => |v| v as u64;
    *mut Vec3 => |v| v as u64;
    *mut Guid => |v| v as u64;
    *mut u64 => |v| v as u64;
}
impl Argument for Guid {
    fn put(self, to: &mut Vec<u64>) {
        to.extend([self.low, self.high]);
    }
}
impl Argument for Vec3 {
    fn put(self, to: &mut Vec<u64>) {
        let pair = |a: f32, b: f32| u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32;
        to.extend([pair(self.x, self.y), pair(self.z, 0.0)]);
    }
}

/// A result: read from the slots a handler wrote.
pub trait Answer {
    fn take(out: &[u64; 4]) -> Self;
}
impl Answer for () {
    fn take(_: &[u64; 4]) {}
}
impl Answer for bool {
    fn take(out: &[u64; 4]) -> bool {
        out[0] & 0xFF != 0
    }
}
impl Answer for i32 {
    fn take(out: &[u64; 4]) -> i32 {
        out[0] as u32 as i32
    }
}
impl Answer for u32 {
    fn take(out: &[u64; 4]) -> u32 {
        out[0] as u32
    }
}
impl Answer for u64 {
    fn take(out: &[u64; 4]) -> u64 {
        out[0]
    }
}
impl Answer for f32 {
    fn take(out: &[u64; 4]) -> f32 {
        f32::from_bits(out[0] as u32)
    }
}
impl Answer for Guid {
    fn take(out: &[u64; 4]) -> Guid {
        Guid { low: out[0], high: out[1] }
    }
}
impl Answer for Vec3 {
    fn take(out: &[u64; 4]) -> Vec3 {
        let half = |v: u64, high: bool| f32::from_bits(if high { (v >> 32) as u32 } else { v as u32 });
        Vec3::new(half(out[0], false), half(out[0], true), half(out[1], false))
    }
}

/// The hash a handler is for, out of its code (`code` from its first byte):
/// `cmp dword [rcx+10h], 0; js far`, and at `far` a `mov r64, hash`. `None`
/// where that is not what is there.
pub(crate) fn hash_of(code: &[u8]) -> Option<u64> {
    let at = code.get(..64)?.windows(4).position(|w| w == [0x83, 0x79, 0x10, 0x00])?;
    let far = (at + 4..at + 16).find_map(|i| match *code.get(i..i + 6)? {
        [0x78, by, ..] => Some(i as i64 + 2 + i64::from(by as i8)),
        [0x0F, 0x88, a, b, c, d] => Some(i as i64 + 6 + i64::from(i32::from_le_bytes([a, b, c, d]))),
        _ => None,
    })?;
    let far = code.get(usize::try_from(far).ok()?..)?;
    let mov = far.windows(10).take(16).find(|w| w[0] == 0x48 && (0xB8..=0xBF).contains(&w[1]))?;
    Some(u64::from_le_bytes(mov[2..].try_into().ok()?))
}

/// Whether `code` is the handler of the native `hash`, also when another mod's hook is on its first bytes.
fn is_for(code: &[u8], hash: u64) -> bool {
    hash_of(code) == Some(hash)
        || super::metaped::hooked(code)
            && code.windows(10).any(|w| w[0] == 0x48 && (0xB8..=0xBF).contains(&w[1]) && w[2..] == hash.to_le_bytes())
}

/// The image's base, and the natives whose handlers are what they should be.
struct Found {
    base: usize,
    handlers: Vec<Native>,
}
static FOUND: OnceLock<Found> = OnceLock::new();

/// Whether the code at `native`'s place in the image at `base` is its handler.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub unsafe fn there(base: usize, native: Native) -> bool {
    // SAFETY: the caller's image; every offset is far inside its `.text`.
    is_for(unsafe { std::slice::from_raw_parts((base + native.1) as *const u8, 512) }, native.0)
}

/// Looks at every handler of [`ALL`] in the image at `base`; the names of those that are not what they should be.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub unsafe fn find(base: usize) -> Vec<&'static str> {
    // SAFETY: the caller's image.
    let (handlers, bad): (Vec<_>, Vec<_>) = ALL.iter().partition(|(_, n)| unsafe { there(base, *n) });
    let _ = FOUND.set(Found { base, handlers: handlers.into_iter().map(|&(_, n)| n).collect() });
    bad.into_iter().map(|&(name, _)| name).collect()
}

/// For a test alone in its process: these natives count as found in the image at `base`.
#[cfg(test)]
pub fn pretend(base: usize) {
    let _ = FOUND.set(Found { base, handlers: ALL.iter().map(|n| n.1).collect() });
}

/// Where the image is (0: [`find`] was not called).
pub fn base() -> usize {
    FOUND.get().map_or(0, |f| f.base)
}

pub fn has(native: Native) -> bool {
    FOUND.get().is_some_and(|f| f.handlers.contains(&native))
}

fn packed(put: impl FnOnce(&mut Vec<u64>)) -> Call {
    let mut slots = Vec::with_capacity(ARGUMENTS);
    put(&mut slots);
    let mut call = Call {
        arguments: std::ptr::null_mut(),
        result: std::ptr::null_mut(),
        count: slots.len() as i32,
        reserved: 0,
        aligned: 0,
        slots: [0; ARGUMENTS],
        out: [0; 4],
    };
    call.slots[..slots.len()].copy_from_slice(&slots);
    call
}

/// Calls `native`; nothing (and zero) if its handler was not found.
///
/// # Safety
/// On the title's script thread, with the arguments the native takes.
pub unsafe fn call<R: Answer>(native: Native, put: impl FnOnce(&mut Vec<u64>)) -> R {
    let mut call = packed(put);
    let me: *mut Call = &mut call;
    // SAFETY: our own `Call`, alive through the handler; the handler's address was checked ([`has`]).
    unsafe {
        (*me).arguments = (&raw mut (*me).slots).cast();
        (*me).result = (&raw mut (*me).out).cast();
        if has(native) {
            let handler: unsafe extern "C" fn(*mut Call) = std::mem::transmute(base() + native.1);
            handler(me);
        }
        R::take(&(*me).out)
    }
}

/// `native!(NAME, argument, ...)`: calls it with the arguments packed in order.
macro_rules! native {
    ($native:expr $(, $argument:expr)*) => {{
        // SAFETY: only the script thread's tick calls this, with the arguments gta6master established.
        unsafe { $crate::mods::natives::call($native, |_to| { $($crate::mods::natives::Argument::put($argument, _to);)* }) }
    }};
}
pub(crate) use native;

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn a_call_is_laid_out_as_the_handlers_read_it() {
        assert_eq!(offset_of!(Call, arguments), 0);
        assert_eq!(offset_of!(Call, result), 8);
        assert_eq!(offset_of!(Call, count), 0x10);
        assert_eq!(offset_of!(Call, slots), 0x20);
        assert_eq!(offset_of!(Call, out), 0x120);
        assert_eq!((size_of::<Guid>(), align_of::<Guid>(), size_of::<Vec3>()), (16, 16, 16));
    }

    #[test]
    fn arguments_take_the_slots_the_title_gives_them() {
        let call = packed(|to| {
            Guid { low: 1, high: 2 }.put(to);
            Vec3::new(1.0, 2.0, 3.0).put(to);
            true.put(to);
            (-1i32).put(to);
            0.5f32.put(to);
        });
        assert_eq!(call.count, 7);
        assert_eq!(call.slots[..2], [1, 2]);
        assert_eq!(call.slots[2], 0x4000_0000_3F80_0000);
        assert_eq!(call.slots[3], 0x4040_0000);
        assert_eq!(call.slots[4..7], [1, 0xFFFF_FFFF, 0x3F00_0000]);
        assert_eq!(Vec3::take(&[call.slots[2], call.slots[3], 0, 0]), Vec3::new(1.0, 2.0, 3.0));
        assert!(!bool::take(&[0xFF00, 0, 0, 0]), "a bool is one byte");
    }

    /// GET_ENTITY-like stub as the title has them.
    fn stub(hash: u64, long: bool) -> Vec<u8> {
        let mut c = vec![0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE];
        if long {
            c.extend([0x0F, 0x88, 0x40, 0, 0, 0]);
        } else {
            c.extend([0x78, 0x40]);
        }
        c.resize(c.len() + 0x40, 0x90);
        c.extend([0x48, 0x8B, 0x06, 0x48, 0xB9]);
        c.extend(hash.to_le_bytes());
        c.resize(512, 0xCC);
        c
    }

    #[test]
    fn a_handler_says_its_hash_and_other_code_does_not() {
        assert_eq!(hash_of(&stub(GET_PLAYER_PED.0, false)), Some(GET_PLAYER_PED.0));
        assert_eq!(hash_of(&stub(GET_PLAYER_PED.0, true)), Some(GET_PLAYER_PED.0));
        assert_eq!(hash_of(&[0x90; 512]), None);
        assert_eq!(hash_of(&[]), None);
        let mut cut = stub(7, false);
        cut.truncate(70);
        assert_eq!(hash_of(&cut), None);
    }

    #[test]
    fn a_handler_another_mod_has_hooked_is_still_known() {
        let hash = GET_PLAYER_PED.0;
        for long in [false, true] {
            let own = stub(hash, long);
            let mut short = own.clone();
            short[..5].copy_from_slice(&[0xE9, 1, 2, 3, 4]);
            let mut far = own.clone();
            far[..14].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
            assert!(is_for(&own, hash) && is_for(&short, hash) && is_for(&far, hash));
            assert!(!is_for(&own, 7) && !is_for(&short, 7) && !is_for(&far, 7));
        }
    }

    #[test]
    fn without_the_title_a_native_is_not_called() {
        assert!(!has(GET_PLAYER_PED));
        let ped: Guid = native!(GET_PLAYER_PED, 0i32);
        assert_eq!(ped, Guid::default());
    }

    #[test]
    fn no_native_is_listed_twice() {
        for (i, (name, n)) in ALL.iter().enumerate() {
            assert!(ALL[i + 1..].iter().all(|(_, o)| o.0 != n.0 && o.1 != n.1), "{name}");
        }
    }
}
