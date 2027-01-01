//! The skull vest's own picture in the weapon wheel. The game keeps every item's pictures as names of textures in its
//! interface store, and both black vests name the same green vest. The skull vest gets the names of two pictures of a tool
//! bag no item has, and the game's reads of those two are answered from memory with ours: through DirectStorage's own
//! memory source, which the game uses too. No game file is changed. Where a layer has taken DirectStorage out of the game
//! (Tequila's native version), the layer's own reads are answered instead: see `layer.rs`.

use std::ffi::{c_char, c_void};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualAlloc, VirtualProtect,
};

use crate::data::{SKULL_VEST, read, write};
use crate::layer;
use crate::mods::{read_u32, read_u64};

/// The items' names and pictures (1.0.2.1): rows of 48 bytes, in the order of the item.
const TABLE: usize = 0xABB_75A0;
const ROW: usize = 48;
/// DirectStorage's factory, and the interface the game asks a queue for.
const FACTORY: usize = 0x78F_5E78;
const QUEUE_ID: usize = 0x62F_C7F8;
/// The game's code that names both.
const SIGNS: [(usize, [u8; 7]); 2] =
    [(0x1D8_E4E2, [0x48, 0x8D, 0x15, 0x8F, 0x79, 0xB6, 0x05]), (0x28C_9579, [0x4C, 0x8D, 0x05, 0x78, 0x32, 0xA3, 0x03])];
const CREATE_QUEUE: usize = 10;
const RELEASE: usize = 2;
const ENQUEUE: usize = 3;
/// A picture of 256 x 256, as the game holds it.
const SIZE: usize = 0x1_0000;

/// One of the vest's pictures.
struct Picture {
    /// The one both vests have.
    own: u64,
    /// The one no item has, and where the game reads it in its store.
    spare: u64,
    offset: u64,
    stored: u32,
    ours: &'static [u8; SIZE],
}

/// In colour, and greyed out (where a vest can't be put on).
static PICTURES: [Picture; 2] = [
    Picture { own: 0x992E_403A_2CD3_17E5, spare: 0x1829_CDCD_C46C_A59A, offset: 0x4CC_A200, stored: 29_112, ours: include_bytes!("../art/wheel.bin") },
    Picture { own: 0xDA39_4E71_B7CC_7210, spare: 0x9311_8FA9_599E_1C92, offset: 0x1CA3_BC00, stored: 8_795, ours: include_bytes!("../art/wheel-grey.bin") },
];

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum State {
    /// The items aren't loaded.
    Away,
    /// The game's own pictures.
    Own,
    Ours,
    /// Neither: another version or another mod.
    Strange,
}

/// `DSTORAGE_REQUEST` as this game passes it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
struct Request {
    options: u64,
    destination: u64,
    page: u64,
    destination_size: u32,
    source: u64,
    offset: u64,
    source_size: u32,
    between: u32,
    tag: u64,
    name: u64,
}
const _: () = assert!(size_of::<Request>() == 0x48 && std::mem::offset_of!(Request, source_size) == 0x30);

#[repr(C)]
struct QueueDesc {
    source: u64,
    capacity: u16,
    priority: i8,
    name: *const c_char,
    unknown: u64,
}

/// Where the queue's method was replaced: the slot, the game's own and ours.
struct Hook {
    slot: usize,
    own: usize,
    ours: usize,
}

static TRIED: AtomicBool = AtomicBool::new(false);
/// The plugin is about to be unloaded: nothing is hooked any more.
static ENDED: AtomicBool = AtomicBool::new(false);
/// The notes of the method in front of a layer's reads, once it is there.
static LAYER: OnceLock<&'static layer::Notes> = OnceLock::new();
static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
/// The counters of the reads that were answered (in the memory that is never freed).
static COUNTERS: AtomicUsize = AtomicUsize::new(0);

/// The method: looks for the two reads, points them at our pictures and goes on to the game's own.
fn code(pixels: [usize; 2], counters: [usize; 2], own: usize) -> Vec<u8> {
    let mut c = Vec::new();
    for (i, p) in PICTURES.iter().enumerate() {
        let mut out = Vec::new(); // the jumps to the next one
        let mut skip = |c: &mut Vec<u8>| {
            c.extend([0x75, 0]);
            out.push(c.len());
        };
        c.extend([0x48, 0xB8]);
        c.extend(p.offset.to_le_bytes()); // mov rax, offset
        c.extend([0x48, 0x39, 0x42, 0x28]); // cmp [rdx+28h], rax
        skip(&mut c);
        c.extend([0x81, 0x7A, 0x30]);
        c.extend(p.stored.to_le_bytes()); // cmp dword [rdx+30h], stored
        skip(&mut c);
        c.extend([0x81, 0x7A, 0x18]);
        c.extend((SIZE as u32).to_le_bytes()); // cmp dword [rdx+18h], size
        skip(&mut c);
        c.extend([0x8B, 0x02, 0x25]);
        c.extend(0x0040_001Fu32.to_le_bytes()); // mov eax, [rdx]; and eax, memory source | codec
        c.extend([0x83, 0xF8, 0x01]); // cmp eax, zlib
        skip(&mut c);
        c.extend([0x48, 0xB8]);
        c.extend((pixels[i] as u64).to_le_bytes()); // mov rax, pixels
        c.extend([0x48, 0x89, 0x42, 0x20]); // mov [rdx+20h], rax
        c.extend([0x48, 0x83, 0x22, 0xE0]); // and qword [rdx], not codec
        c.extend([0x81, 0x0A]);
        c.extend(0x0040_0000u32.to_le_bytes()); // or dword [rdx], memory source
        c.extend([0x48, 0xC7, 0x42, 0x28, 0, 0, 0, 0]); // mov qword [rdx+28h], 0
        c.extend([0xC7, 0x42, 0x30]);
        c.extend((SIZE as u32).to_le_bytes()); // mov dword [rdx+30h], size
        c.extend([0x48, 0xB8]);
        c.extend((counters[i] as u64).to_le_bytes()); // mov rax, counter
        c.extend([0xF0, 0xFF, 0x00]); // lock inc dword [rax]
        let end = c.len();
        for at in out {
            c[at - 1] = u8::try_from(end - at).expect("a short jump");
        }
    }
    c.extend([0x48, 0xB8]);
    c.extend((own as u64).to_le_bytes()); // mov rax, own
    c.extend([0xFF, 0xE0]); // jmp rax
    c
}

/// Our method, in memory that is never freed: a reading thread may be in it, or the layer in our pictures, when the
/// plugin is unloaded.
fn method(own: usize) -> Option<usize> {
    // SAFETY: new memory of our own, filled before anything else knows it.
    unsafe {
        let data = VirtualAlloc(std::ptr::null(), SIZE * 2 + 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
        let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if data == 0 || page.is_null() {
            return None;
        }
        let pixels = [data, data + SIZE];
        for (p, at) in PICTURES.iter().zip(pixels) {
            std::ptr::copy_nonoverlapping(p.ours.as_ptr(), at as *mut u8, SIZE);
        }
        let counters = data + SIZE * 2;
        let code = code(pixels, [counters, counters + 4], own);
        std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
        let mut was = 0;
        if VirtualProtect(page, 0x1000, PAGE_EXECUTE_READ, &mut was) == 0 {
            return None;
        }
        COUNTERS.store(counters, Ordering::Relaxed);
        Some(page as usize)
    }
}

/// Changes a method slot in one go, if it holds `from`.
fn swap(slot: usize, from: usize, to: usize) -> bool {
    let mut was: PAGE_PROTECTION_FLAGS = 0;
    // SAFETY: an aligned slot of a method table that was just read; threads that call through it see one or the other.
    unsafe {
        if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut was) == 0 {
            return false;
        }
        let did = (*(slot as *const AtomicUsize)).compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst).is_ok();
        let mut ours = 0;
        VirtualProtect(slot as *const c_void, 8, was, &mut ours);
        did
    }
}

/// The method table all of the game's reading queues share: a queue is asked for as the game does, and let go.
fn queue_methods(base: usize) -> Option<usize> {
    if !SIGNS.iter().all(|(at, sign)| read(base + at, 7).as_deref() == Some(&sign[..])) {
        return None;
    }
    let factory = read_u64(base + FACTORY)? as usize;
    let create = read_u64(read_u64(factory)? as usize + CREATE_QUEUE * 8)? as usize;
    let desc = QueueDesc { source: 0, capacity: 64, priority: 0, name: c"skull vest".as_ptr(), unknown: 1 };
    let mut queue = 0usize;
    // SAFETY: the factory's method, called with what the game itself passes; the queue is ours until its release.
    unsafe {
        let create: extern "system" fn(usize, *const QueueDesc, usize, *mut usize) -> i32 = std::mem::transmute(create);
        if create(factory, &desc, base + QUEUE_ID, &mut queue) < 0 || queue == 0 {
            return None;
        }
        let methods = read_u64(queue)? as usize;
        let release: extern "system" fn(usize) -> u32 = std::mem::transmute(read_u64(methods + RELEASE * 8)? as usize);
        release(queue);
        Some(methods)
    }
}

/// From now on the two reads bring our pictures.
fn hook(slot: usize) -> bool {
    hook_with(slot, method)
}

/// Puts what `make` gives (for the slot's own method) into the slot.
fn hook_with(slot: usize, make: impl FnOnce(usize) -> Option<usize>) -> bool {
    let mut hook = HOOK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = &*hook {
        // Another mod may have put its own on top of it: it goes on to ours.
        return h.slot == slot;
    }
    let Some(own) = read_u64(slot).map(|v| v as usize) else { return false };
    let Some(ours) = make(own) else { return false };
    let did = swap(slot, own, ours);
    if did {
        *hook = Some(Hook { slot, own, ours });
    }
    did
}

fn unhook() {
    let mut hook = HOOK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = hook.take() {
        let did = swap(h.slot, h.ours, h.own);
        tracing::info!(did, "picture reads are the game's own again");
    }
}

/// Where a layer reads the game's files: watches those reads (from the first call on), and says whether the skull vest can
/// have its pictures by now: once the interface store was read and is the one we know. `None`: there is no such layer.
pub fn watch(base: usize) -> Option<bool> {
    if ENDED.load(Ordering::Relaxed) {
        return None;
    }
    if LAYER.get().is_none() {
        if !layer::there(base) {
            return None;
        }
        let piece = read_u64(base + layer::PIECE_SLOT)? as usize;
        let did = hook_with(base + layer::PART_SLOT, |part| {
            let (ours, notes) = layer::method(part, piece, [PICTURES[0].ours, PICTURES[1].ours])?;
            LAYER.set(notes).is_ok().then_some(ours)
        });
        tracing::info!(did, "this layer reads the game's files itself: its picture reads are watched");
    }
    let notes = LAYER.get()?;
    let hooked = HOOK.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    // (Read in another way than we know, a spare picture would show its tool bag: rather the game's green vest.)
    Some(hooked && notes.seen().is_some() && notes.others.load(Ordering::Relaxed) == 0)
}

/// For the log, where a layer reads the files: where the store's table is, and how often our pictures were read otherwise.
pub fn watched() -> Option<(u64, u32)> {
    LAYER.get().map(|n| (n.table.load(Ordering::Relaxed), n.others.load(Ordering::Relaxed)))
}

/// Before the plugin is unloaded: the game's own pictures, read by its own methods.
pub fn end(base: usize) -> State {
    ENDED.store(true, Ordering::Relaxed);
    set(base, false)
}

/// Where the game reads the two pictures, and how long they are there.
#[cfg(test)]
pub fn places() -> [(u64, u32); 2] {
    [0, 1].map(|i| (PICTURES[i].offset, PICTURES[i].stored))
}

/// How often each picture was read.
pub fn reads() -> [u32; 2] {
    if let Some(notes) = LAYER.get() {
        return [0, 1].map(|i| notes.reads[i].load(Ordering::Relaxed));
    }
    let at = COUNTERS.load(Ordering::Relaxed);
    if at == 0 {
        return [0; 2];
    }
    // SAFETY: our counters, never freed.
    [0, 4].map(|o| unsafe { (*((at + o) as *const AtomicU32)).load(Ordering::Relaxed) })
}

/// The skull vest's two pictures in the game's table.
fn entries(base: usize) -> Option<usize> {
    let table = read_u64(base + TABLE)? as usize;
    let (rows, count) = (read_u64(table + 0x110)? as usize, (read_u32(table + 0x118)? & 0xFFFF) as usize);
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = (low + high) / 2;
        let key = read_u32(rows + mid * ROW)?;
        if key == SKULL_VEST {
            let row = rows + mid * ROW;
            return (read_u32(row + 0x28)? & 0xFFFF == 2).then_some(read_u64(row + 0x20)? as usize);
        }
        if key < SKULL_VEST { low = mid + 1 } else { high = mid }
    }
    None
}

fn state(at: usize) -> State {
    let is = |ours: bool| PICTURES.iter().enumerate().all(|(i, p)| read_u64(at + i * 24) == Some(if ours { p.spare } else { p.own }));
    if is(true) {
        State::Ours
    } else if is(false) {
        State::Own
    } else {
        State::Strange
    }
}

fn name(at: usize, ours: bool) {
    for (i, p) in PICTURES.iter().enumerate() {
        write(at + i * 24, &(if ours { p.spare } else { p.own }).to_le_bytes());
    }
}

/// Gives the skull vest its own pictures (`on`; where a layer reads the files: once [`watch`] says so), or the game's own
/// back. Answers what it has now. From a script tick.
pub fn set(base: usize, on: bool) -> State {
    let watched = watch(base);
    let on = watched.unwrap_or(on);
    let at = entries(base);
    let now = at.map_or(State::Away, state);
    match (at, on) {
        // The reads first: a picture named before that would come as a tool bag, and stay.
        (Some(at), true) if now == State::Own => {
            let hooked = HOOK.lock().unwrap_or_else(|e| e.into_inner()).is_some();
            if hooked {
                name(at, true);
            } else if !TRIED.swap(true, Ordering::Relaxed) {
                // Once: what doesn't work now won't later.
                let did = queue_methods(base).is_some_and(|m| hook(m + ENQUEUE * 8));
                tracing::info!(did, "picture reads are answered");
                if did {
                    name(at, true);
                }
            }
        }
        (at, false) => {
            if let Some(at) = at
                && now == State::Ours
            {
                name(at, false);
            }
            // A layer's reads are watched on: how else would the store be seen.
            if watched.is_none() {
                unhook();
            }
        }
        _ => {}
    }
    at.map_or(State::Away, state)
}

#[cfg(test)]
mod tests {
    use super::*;

    static GOT: Mutex<Vec<(usize, Request)>> = Mutex::new(Vec::new());
    extern "system" fn enqueue(this: usize, r: *const Request) {
        // SAFETY: the test's request.
        GOT.lock().unwrap().push((this, unsafe { *r }));
    }

    fn game_read(p: &Picture) -> Request {
        Request { options: 0x1000_0001, destination: 0x1234_5000, page: 7, destination_size: SIZE as u32, source: 0xABCD, offset: p.offset, source_size: p.stored, between: 3, tag: 9, name: 11 }
    }

    #[test]
    fn answers_only_the_two_reads() {
        let methods: Box<[usize; 12]> = Box::new([0, 0, 0, enqueue as *const () as usize, 0, 0, 0, 0, 0, 0, 0, 0]);
        let slot = &raw const methods[ENQUEUE] as usize;
        assert!(hook(slot) && hook(slot));
        let ask = |mut r: Request| {
            // SAFETY: whatever the slot holds now.
            let f: extern "system" fn(usize, *mut Request) = unsafe { std::mem::transmute(read_u64(slot).unwrap() as usize) };
            f(42, &mut r);
            let (this, got) = GOT.lock().unwrap().pop().unwrap();
            assert!(this == 42 && GOT.lock().unwrap().is_empty());
            got
        };
        for (i, p) in PICTURES.iter().enumerate() {
            let r = game_read(p);
            let got = ask(r);
            assert_eq!(got, Request { options: 0x1040_0000, source: got.source, offset: 0, source_size: SIZE as u32, ..r });
            assert_eq!(read(got.source as usize, SIZE).unwrap(), p.ours);
            assert_eq!(reads()[i], 1);
            // Anything else passes as it is.
            for other in [
                Request { offset: r.offset + 0x100, ..r },
                Request { source_size: r.source_size - 1, ..r },
                Request { destination_size: 0x8000, ..r },
                Request { options: 2 * 7, ..r },
                Request { options: 0x40_0001, ..r },
                Request { options: 0, ..r },
            ] {
                assert_eq!(ask(other), other);
            }
        }
        assert_eq!(reads(), [1, 1]);
        unhook();
        assert_eq!(methods[ENQUEUE], enqueue as *const () as usize);
        assert_eq!(ask(game_read(&PICTURES[0])), game_read(&PICTURES[0]));
    }

    #[test]
    fn finds_and_names_the_vests_pictures() {
        let mut pics = [0u64; 6];
        (pics[0], pics[1], pics[3]) = (PICTURES[0].own, 5, PICTURES[1].own);
        for place in 0..5usize {
            let mut rows = vec![0u8; ROW * 5];
            for i in 0..5 {
                let key = (SKULL_VEST as i64 + (i as i64 - place as i64) * 1000) as u32;
                rows[i * ROW..i * ROW + 4].copy_from_slice(&key.to_le_bytes());
            }
            let row = place * ROW;
            rows[row + 0x20..row + 0x28].copy_from_slice(&(pics.as_mut_ptr() as u64).to_le_bytes());
            rows[row + 0x28] = 2;
            let mut table = vec![0u64; 0x24];
            table[0x22] = rows.as_ptr() as u64;
            table[0x23] = 5;
            let pointer = Box::new(table.as_ptr() as u64);
            let base = (&raw const *pointer as usize).wrapping_sub(TABLE);
            let at = entries(base).unwrap();
            assert_eq!(state(at), State::Own);
            name(at, true);
            assert_eq!(state(at), State::Ours);
            assert_eq!(pics[1], 5);
            name(at, false);
            assert_eq!(state(at), State::Own);
            rows[row] ^= 1;
            assert_eq!(entries(base), None);
        }
    }

    /// The running game, looked at from outside: SKULL_PID and SKULL_BASE.
    #[test]
    #[ignore]
    fn the_running_games_pictures() {
        let base = crate::data::tests::running();
        assert!(SIGNS.iter().all(|(at, sign)| read(base + at, 7).as_deref() == Some(&sign[..])));
        let at = entries(base).unwrap();
        println!("pictures at {at:x}: {:?}", state(at));
        let factory = read_u64(base + FACTORY).unwrap() as usize;
        println!("factory {factory:x}, create {:x}", read_u64(read_u64(factory).unwrap() as usize + CREATE_QUEUE * 8).unwrap());
        println!("queue id {:x?}", read(base + QUEUE_ID, 16).unwrap());
    }
}
