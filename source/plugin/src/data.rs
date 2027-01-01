//! The vest in the game's loaded clothing data, all edits in memory: the unused model record the loose files replace
//! gets the military vest's class, fit tags and strap rules; a shape list only three unused items have points at that
//! model; an unused colour preset becomes the Black vest's with a white skull zone. The game has its Black vest twice for
//! Jason: the second is pointed at them, so it is a vest of its own on the weapon wheel. Everything is found by its contents, and written only when it is
//! exactly the game's own or already ours.

use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQueryEx};
use windows_sys::Win32::System::ProcessStatus::GetMappedFileNameW;
use windows_sys::Win32::Foundation::HANDLE;

const ARMOUR_SLOT: u32 = 0xF8BB_65BE;
/// Shape lists: Jason's vests' own, and the one that becomes the skull vest's.
const VEST_SHAPES: u32 = 0xFC1A_65C3;
pub const SKULL_SHAPES: u32 = 0x45BE_4A85;
/// Colour presets: the Black vest's, and the one that becomes the skull vest's (no item of the game has it).
const BLACK_PRESET: u32 = 0x4A4B_43F4;
pub const SKULL_PRESET: u32 = 0x3F36_6224;
/// The items whose shapes SKULL_SHAPES are: they get VEST_SHAPES, the same shapes in the game's data.
const SHARERS: [u32; 3] = [0x82C4_094B, 0x6A2F_99FE, 0x858E_AA22];
/// Jason's vests: (item, its own colour preset). All have VEST_SHAPES.
pub const VESTS: [(u32, u32); 8] = [
    (0x63EE_BFA8, 0x4A4B_43F4),
    (0x2A43_4C52, 0x4A4B_43F4),
    (0xA517_41F8, 0x2E2B_2177),
    (0xCF6B_169F, 0x2E2B_2177),
    (0x3CB0_712C, 0x2C5D_1DDB),
    (0x9250_1C6A, 0x2C5D_1DDB),
    (0x03FC_7FC1, 0xA2C7_6512),
    (0xE11D_3A03, 0xA2C7_6512),
];

/// The game's second "Body Armor (Black)" of Jason's: the skull vest. The first stays as it is.
pub const SKULL_VEST: u32 = 0x2A43_4C52;

/// The model the loose files replace (giletlifevest_mr1_000_regular_c_full_ws00) and its near and far versions.
pub const MODEL: u64 = 0xBCB1_950A_63DA_974C;
pub const MODEL_LO: u64 = 0x6C40_7C58_B23E_C823;
pub const MODEL_HI: u64 = 0x3206_027E_6FD5_D2A0;
/// The military vest's shape the model was made from.
const VEST_MODEL: u64 = 0x19B9_AD89_5BA0_7892;

/// The model record's lists, one after another: strap rules (4), two fit tags, two names, two more fit tags.
const LISTS: [u32; 10] = [
    0xDEDB_9DFF, 0x6425_EF3E, 0x1B6E_4E16, 0x8E3A_DF4F, 0x0854_606E, 0xB0CA_5F60, 0x7FED_7297, 0xE14F_DC76, 0x8B53_010A, 0xF323_147A,
];
/// The military vest's. A model file may already have some of them.
const VEST_LISTS: [u32; 10] = [
    0xDEDB_9DFF, 0x94FE_C101, 0x30EF_BE46, 0x8E3A_DF4F, 0x4498_4212, 0x1B2E_E2CA, 0x7FED_7297, 0xE14F_DC76, 0x9CC5_6FA6, 0x7BBD_9A4A,
];
const RULES_KIND: u32 = 0x179C_8D5C;
/// The kind of the list after it (the first two fit tags).
const TAGS_KIND: u32 = 0x4244_02FA;
const LIFE_CLASS: u8 = 1;
const ARMOUR_CLASS: u8 = 0x17;

/// Where the interface store keeps the two pictures the skull vest's take the place of: each one's word and the next one's
/// in the store's own table (place in the file, codec, length). Kept inverted, so only the game's table looks like it.
const STORE: [[u64; 2]; 2] = [
    [!0xC480_1FC9_6004_CCA2, !0x0950_1FCD_4404_CD20],
    [!0x1A50_BBF3_E01C_A3BC, !0x0B40_BBF7_E01C_A3E0],
];

/// Those words as the game's table has them. (Not to be kept in ordinary memory: the search would find them.)
pub fn stock_words() -> [[u64; 2]; 2] {
    // (Else the compiler turns them round itself, and they lie in the plugin as they are in the game.)
    std::hint::black_box(STORE).map(|s| s.map(|w| !std::hint::black_box(w)))
}

const ITEM: usize = 0x58;
const SHAPE: usize = 0xB8;
const PRESET: usize = 0xB0;
/// The most any record above needs.
const LOOK: usize = 0x100;

/// The process whose memory is looked at: our own (a test looks at the running game from outside).
fn process() -> HANDLE {
    #[cfg(test)]
    if let Some(&p) = tests::GAME.get() {
        return p as HANDLE;
    }
    // SAFETY: always works.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() }
}

pub fn read(at: usize, n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    copy(at, &mut b).then_some(b)
}

/// Copies our own memory; false where it can't all be read (the game may free it meanwhile).
fn copy(at: usize, into: &mut [u8]) -> bool {
    let mut got = 0;
    // SAFETY: the kernel copies at most the length of `into`, and fails where there is nothing to read.
    let ok = unsafe { ReadProcessMemory(process(), at as *const _, into.as_mut_ptr().cast(), into.len(), &mut got) };
    at != 0 && ok != 0 && got == into.len()
}

pub fn write(at: usize, b: &[u8]) -> bool {
    if read(at, b.len()).as_deref() == Some(b) {
        return true;
    }
    let mut done = 0;
    // SAFETY: into our own memory; the kernel fails where it can't be written.
    let ok = unsafe { WriteProcessMemory(process(), at as *const _, b.as_ptr().cast(), b.len(), &mut done) };
    ok != 0 && done == b.len()
}

fn w32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}
fn w64(b: &[u8], at: usize) -> u64 {
    u64::from(w32(b, at)) | u64::from(w32(b, at + 4)) << 32
}
fn words(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()
}
fn bytes(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// Where everything is.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Found {
    /// The model's record: where its class byte is.
    pub class: Vec<usize>,
    pub lists: Vec<usize>,
    /// Shape lists' records, with shapes only (a second table of the game's has none).
    pub skull_shapes: Vec<usize>,
    pub vest_shapes: Vec<usize>,
    pub sharers: Vec<usize>,
    pub vests: Vec<(usize, u32)>,
    pub skull_preset: Vec<usize>,
    pub black_preset: Vec<usize>,
    /// The words of [`STORE`]: (where, which picture). Not needed for the vest itself.
    pub store: Vec<(usize, usize)>,
}

impl Found {
    /// Whether the interface store is the game's own where the skull vest's pictures come from. Not when another mod
    /// has built that store anew: the vest then keeps the game's green picture.
    pub fn pictures(&self) -> bool {
        (0..STORE.len()).all(|n| self.store.iter().any(|s| s.1 == n))
    }

    /// What is missing, for the log.
    pub fn missing(&self) -> Vec<&'static str> {
        [
            (self.class.is_empty(), "model record"),
            (self.lists.is_empty(), "model lists"),
            (self.skull_shapes.is_empty(), "shape list"),
            (self.vest_shapes.is_empty(), "vest shapes"),
            (self.sharers.len() < 3, "sharing items"),
            (!self.vests.iter().any(|v| v.1 == SKULL_VEST), "Jason's vests"),
            (self.skull_preset.is_empty(), "colour preset"),
            (self.black_preset.is_empty(), "Black preset"),
        ]
        .into_iter()
        .filter_map(|(no, what)| no.then_some(what))
        .collect()
    }

    /// Drops what is in the ranges `ours`.
    fn leave(&mut self, ours: &[std::ops::Range<usize>]) {
        let keep = |at: &usize| !ours.iter().any(|r| r.contains(at));
        for list in [
            &mut self.class,
            &mut self.lists,
            &mut self.skull_shapes,
            &mut self.vest_shapes,
            &mut self.sharers,
            &mut self.skull_preset,
            &mut self.black_preset,
        ] {
            list.retain(keep);
        }
        self.vests.retain(|v| keep(&v.0));
        self.store.retain(|s| keep(&s.0));
    }

    fn add(&mut self, o: Found) {
        self.class.extend(o.class);
        self.lists.extend(o.lists);
        self.skull_shapes.extend(o.skull_shapes);
        self.vest_shapes.extend(o.vest_shapes);
        self.sharers.extend(o.sharers);
        self.vests.extend(o.vests);
        self.skull_preset.extend(o.skull_preset);
        self.black_preset.extend(o.black_preset);
        self.store.extend(o.store);
    }
}

/// An item's record: (item, shapes, colour preset).
fn item(b: &[u8]) -> Option<(u32, u32, u32)> {
    (b.len() >= ITEM && w32(b, 24) == ARMOUR_SLOT && w32(b, 40) == 1).then(|| (w32(b, 0), w32(b, 4), w32(b, 36)))
}

/// A colour preset with its rows: (values, room) and (colours, room).
fn preset(b: &[u8]) -> Option<((u32, u32), (u32, u32))> {
    let (v, c) = ((w32(b, 0x70), w32(b, 0x74)), (w32(b, 0x80), w32(b, 0x84)));
    let ok = b.len() >= PRESET && w32(b, 8) == 1 && w32(b, 12) == 0xA0 && w64(b, 0x78) != 0 && w64(b, 0x88) != 0;
    ok.then_some((v, c))
}

/// Whether `n` rows of a preset are at `at`: in order of their kind, their last two bytes nothing. A preset the game has
/// freed can still look like one while its rows are other data by now.
fn rows_ok(at: u64, n: u32) -> bool {
    read(at as usize, n as usize * 12).is_some_and(|b| {
        b.chunks_exact(12).all(|r| r[10..12] == [0, 0]) && b.chunks_exact(12).zip(b.chunks_exact(12).skip(1)).all(|(a, c)| w32(a, 0) <= w32(c, 0))
    })
}

/// Looks at the 4-byte place `i` of `b` (which is the memory from `at`).
fn look(b: &[u8], i: usize, at: usize, out: &mut Found) {
    let r = &b[i..];
    let first = w32(r, 0);
    let here = at + i;
    if let Some(n) = std::hint::black_box(&STORE).iter().position(|s| !w64(r, 0) == s[0] && !w64(r, 8) == s[1]) {
        out.store.push((here, n));
        return;
    }
    if first == LISTS[0] {
        if r.len() >= 40 && words(&r[..40]).iter().zip(LISTS.iter().zip(&VEST_LISTS)).all(|(w, (own, ours))| w == own || w == ours) {
            out.lists.push(here);
        }
    } else if first == MODEL as u32 {
        // key, near and far keys, nothing, then the class: a word in the file's copy, the third byte in the game's table.
        if w64(r, 0) == MODEL && w64(r, 8) == MODEL_LO && w64(r, 16) == MODEL_HI && w32(r, 24) == 0 {
            let w = w32(r, 28);
            let is = |c: u32| c == u32::from(LIFE_CLASS) || c == u32::from(ARMOUR_CLASS);
            if is(w) {
                out.class.push(here + 28);
            } else if is(w >> 16) {
                out.class.push(here + 30);
            }
        }
    } else if first == SKULL_PRESET || first == BLACK_PRESET {
        let rows = |v, c| rows_ok(w64(r, 0x78), v) && rows_ok(w64(r, 0x88), c);
        match preset(r) {
            Some(((v, 79), (c, 40))) if first == SKULL_PRESET && matches!((v, c), (79, 40) | (61, 35)) && rows(v, c) => out.skull_preset.push(here),
            Some(((61, _), (35, _))) if first == BLACK_PRESET && rows(61, 35) => out.black_preset.push(here),
            _ => {}
        }
    } else if let Some((id, shapes, colours)) = item(r) {
        if id == SKULL_SHAPES || id == VEST_SHAPES {
            if w32(r, 8) == 3 && w32(r, 12) == 3 && w64(r, 16) != 0 {
                (if id == SKULL_SHAPES { &mut out.skull_shapes } else { &mut out.vest_shapes }).push(here);
            }
        } else if SHARERS.contains(&id) {
            if shapes == SKULL_SHAPES || shapes == VEST_SHAPES {
                out.sharers.push(here);
            }
        } else if let Some(&(_, own)) = VESTS.iter().find(|v| v.0 == id)
            && ((shapes, colours) == (VEST_SHAPES, own) || (shapes, colours) == (SKULL_SHAPES, SKULL_PRESET))
        {
            out.vests.push((here, id));
        }
    }
}

/// The first words worth a look, as a table over their low 16 bits.
fn firsts() -> Vec<bool> {
    let mut t = vec![false; 0x1_0000];
    let all = [LISTS[0], MODEL as u32, SKULL_PRESET, BLACK_PRESET, SKULL_SHAPES, VEST_SHAPES];
    for w in all.into_iter().chain(SHARERS).chain(VESTS.map(|v| v.0)).chain(STORE.map(|s| !s[0] as u32)) {
        t[w as usize & 0xFFFF] = true;
    }
    t
}

/// Looks through `b` (the memory from `at`), records that start in its first `starts` bytes.
fn find_in(b: &[u8], at: usize, starts: usize, firsts: &[bool], out: &mut Found) {
    for (n, w) in b[..starts.min(b.len())].chunks_exact(4).enumerate() {
        if firsts[usize::from(u16::from_le_bytes([w[0], w[1]]))] {
            look(b, n * 4, at, out);
        }
    }
}

/// Where the game's memory can be: a layer puts it anywhere from 4 GB up to 40 bits (VODKA's `address_range`). How far up
/// it really goes differs from PC to PC; the layer's own memory is above.
const GAME_MEMORY: std::ops::Range<usize> = 0x1_0000_0000..0x100_0000_0000;

/// The furthest up a layer can put any of it (46 bits): only looked at when something is missing below.
const FURTHEST: usize = 1 << 46;

/// Looks through the game's own heaps, on a few threads; `everywhere`: all of the memory it could be in.
pub fn search(everywhere: bool) -> Found {
    let mut f = search_in(GAME_MEMORY.start, if everywhere { FURTHEST } else { GAME_MEMORY.end }, everywhere);
    settle(&mut f);
    f
}

/// The model's lists that count: only those the game itself uses.
fn settle(f: &mut Found) {
    // Old copies of the lists: their heads don't point at them.
    f.lists.retain(|&at| rules_count(at).is_some());
    // Lists another mod has changed: known by their heads and their place after the model's record, not by their words.
    if f.lists.is_empty() {
        f.lists = f.class.iter().map(|at| at + CLASS_TO_LISTS).filter(|&at| rules_count(at).is_some()).collect();
        for &at in &f.lists {
            tracing::info!("the model's lists were changed by something else: {:08X?}", read(at, 40).map(|b| words(&b)));
        }
    }
}

/// How far the lists are after the class of the model's record in the game's file, which is loaded as one block.
const CLASS_TO_LISTS: usize = 0x3E08;

/// For the log, when something is missing: what was found, in which kind of memory, and what is where the lists should be.
pub fn explain(f: &Found) {
    let kind = |at: usize| {
        // SAFETY: a query about our own address space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        unsafe { VirtualQueryEx(process(), at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        (info.AllocationBase as usize, info.Type, info.Protect)
    };
    tracing::info!("found so far {f:X?}");
    for &at in &f.class {
        let there = read(at + CLASS_TO_LISTS, 40).map(|b| words(&b));
        tracing::info!("the model's record at {at:X} in {:X?}; where its lists would be: {there:08X?}", kind(at));
    }
}

/// Whether the mapped memory at `at` is a file on the disk: never written to.
fn is_a_file(at: usize) -> bool {
    let mut name = [0u16; 8];
    // SAFETY: our own buffer. A name longer than it still counts.
    unsafe { GetMappedFileNameW(process(), at as *const _, name.as_mut_ptr(), name.len() as u32) != 0 || windows_sys::Win32::Foundation::GetLastError() == windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER }
}

fn search_in(from: usize, to: usize, mapped: bool) -> Found {
    const STEP: usize = 4 << 20;
    // Our own copies of the memory look like the real thing: they are made first, and nothing in them counts.
    let mut buffers: Vec<Vec<u8>> = (0..3).map(|_| vec![0u8; STEP + LOOK]).collect();
    let ours: Vec<_> = buffers.iter().map(|b| b.as_ptr() as usize..b.as_ptr() as usize + b.len()).collect();
    let mut parts = Vec::new();
    // For the log: memory looked at, its highest place, and memory of the same range left out for its kind.
    let (mut looked, mut highest, mut left_out) = (0, 0, 0);
    let mut at = from;
    while at < to {
        // SAFETY: a query about our own address space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQueryEx(process(), at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let end = info.BaseAddress as usize + info.RegionSize;
        // Memory a layer has mapped counts only where the game's can be, not the layer's own above.
        let ours = info.Type == MEM_PRIVATE || mapped && info.Type == MEM_MAPPED && end <= GAME_MEMORY.end && !is_a_file(at);
        if info.State == MEM_COMMIT && ours && info.Protect == PAGE_READWRITE {
            parts.extend((at..end.min(to)).step_by(STEP).map(|p| (p, end.min(to))));
            looked += end.min(to) - at;
            highest = end.min(to);
        } else if info.State == MEM_COMMIT {
            left_out += end.min(to) - at;
        }
        at = end;
    }
    let (next, firsts) = (std::sync::atomic::AtomicUsize::new(0), firsts());
    let mut out = Found::default();
    std::thread::scope(|s| {
        let threads: Vec<_> = buffers
            .iter_mut()
            .map(|b| {
                s.spawn(|| {
                    let mut got = Found::default();
                    while let Some(&(p, end)) = parts.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let n = (end - p).min(STEP + LOOK);
                        if copy(p, &mut b[..n]) {
                            find_in(&b[..n], p, STEP, &firsts, &mut got);
                            continue;
                        }
                        // Part of it was freed or taken meanwhile: page by page, what can't be read as zeros.
                        for (i, page) in b[..n].chunks_mut(0x1000).enumerate() {
                            if !copy(p + i * 0x1000, page) {
                                page.fill(0);
                            }
                        }
                        find_in(&b[..n], p, STEP, &firsts, &mut got);
                    }
                    got
                })
            })
            .collect();
        for t in threads {
            if let Ok(got) = t.join() {
                out.add(got);
            }
        }
    });
    out.leave(&ours);
    tracing::info!(looked_mb = looked >> 20, highest = format_args!("{highest:#x}"), left_out_mb = left_out >> 20, "looked through the game's memory");
    out
}

fn fail(what: &str) -> String {
    format!("The game's clothing data isn't as expected ({what})")
}

/// How far the heads of the model's lists are before their rows: the game's file is loaded as one block.
const HEADS: usize = 0x1C8C;

/// Where the count of the strap rules whose rows are at `rows` is.
fn rules_count(rows: usize) -> Option<usize> {
    let at = rows.checked_sub(HEADS)?;
    let b = read(at, 48)?;
    let head = |i: usize, kind: u32, n: std::ops::RangeInclusive<u32>, rows: usize| {
        w32(&b, i) == kind && w32(&b, i + 4) == 0 && n.contains(&w32(&b, i + 8)) && w64(&b, i + 16) == rows as u64
    };
    (head(0, RULES_KIND, 3..=4, rows) && head(24, TAGS_KIND, 2..=2, rows + 16)).then_some(at + 8)
}

type Puts = Vec<(usize, Vec<u8>)>;

/// What to write for each of the places `all`. A place that turns out to be something else (old data the game has freed)
/// is left alone; at least one must be right.
fn each(all: &[usize], one: impl Fn(usize) -> Result<Puts, String>) -> Result<Puts, String> {
    let mut puts = Vec::new();
    let (mut good, mut why) = (0, String::new());
    for &at in all {
        match one(at) {
            Ok(p) => {
                good += 1;
                puts.extend(p);
            }
            Err(e) => {
                tracing::info!("left alone at {at:#x}: {e}");
                why = e;
            }
        }
    }
    if good == 0 && !all.is_empty() { Err(why) } else { Ok(puts) }
}

/// Everything to write to make the skull vest (model record, shapes, colours): where, and what.
fn plan(f: &Found) -> Result<Puts, String> {
    let mut puts = each(&f.lists, |at| {
        Ok(vec![(rules_count(at).ok_or_else(|| fail("strap rules"))?, bytes(&[3])), (at, bytes(&VEST_LISTS))])
    })?;
    puts.extend(f.class.iter().map(|&at| (at, vec![ARMOUR_CLASS])));
    // Shapes: all three as the vest's shape the model was made from, with our model.
    let shapes_of = |at: usize| read(at + 16, 8).and_then(|p| read(w64(&p, 0) as usize, 3 * SHAPE)).ok_or_else(|| fail("shapes"));
    // A shape's fit file: behind a list of one, behind a pointer, after a table pointer.
    let fit_of = |s: &[u8]| -> Result<usize, String> {
        let p = read(w64(s, 48) as usize + 8, 8).ok_or_else(|| fail("fit"))?;
        Ok(w64(&p, 0) as usize + 8)
    };
    let vest_of = |at: usize| -> Result<(Vec<u8>, Vec<u8>), String> {
        let all = shapes_of(at)?;
        let vest = all.chunks_exact(SHAPE).find(|s| w64(s, 8) == VEST_MODEL).ok_or_else(|| fail("vest shape"))?;
        let fit = read(fit_of(vest)?, 8).ok_or_else(|| fail("fit"))?;
        Ok((vest.to_vec(), fit))
    };
    let (vest, fit) = f.vest_shapes.iter().find_map(|&at| vest_of(at).ok()).ok_or_else(|| fail("vest shapes"))?;
    puts.extend(each(&f.skull_shapes, |at| {
        let mut puts = Vec::new();
        let first = read(at + 16, 8).map(|p| w64(&p, 0) as usize).ok_or_else(|| fail("shapes"))?;
        for (i, s) in shapes_of(at)?.chunks_exact(SHAPE).enumerate() {
            if s[16..24] != vest[16..24] || w32(s, 40) != w32(&vest, 40) {
                return Err(fail("a shape"));
            }
            puts.push((first + i * SHAPE + 8, MODEL.to_le_bytes().to_vec()));
            puts.push((first + i * SHAPE + 24, vest[24..40].to_vec()));
            puts.push((fit_of(s)?, fit.clone()));
            // The one tag these shapes have different from the vest's.
            let (tags, n) = (w64(s, 0xA8) as usize, usize::from(u16::from_le_bytes([s[0xB0], s[0xB1]])));
            for t in 0..n.min(8) {
                let e = read(tags + 24 * t, 24).ok_or_else(|| fail("tags"))?;
                let v = w64(&e, 16) as usize;
                if read(v, 4).is_some_and(|b| w32(&b, 0) == 0x0B07_14D8) {
                    puts.push((v, bytes(&[0x0B29_DF33])));
                }
            }
        }
        Ok(puts)
    })?);
    puts.extend(f.sharers.iter().map(|&at| (at + 4, bytes(&[VEST_SHAPES]))));
    // The Black vest's cloth in one black; zone 4 (the skull) in its own cloth and white.
    let black_of = |black: usize| -> Option<(Vec<u32>, Vec<u8>, Vec<u8>)> {
        let b = read(black, PRESET)?;
        let mut cloth = words(&b[16..0x70]);
        cloth[4] = 0x538F_C723;
        let values = read(w64(&b, 0x78) as usize, 61 * 12)?;
        let mut colours = read(w64(&b, 0x88) as usize, 35 * 12)?;
        let mut white = 0;
        for r in colours.chunks_exact_mut(12) {
            if w32(r, 0) == 0xF574_261B {
                let skull = r[9] == 4;
                r[4..8].copy_from_slice(&if skull { [0xFF; 4] } else { [0x1C, 0x1C, 0x1C, 0xFF] });
                white += usize::from(skull);
            }
        }
        (white == 4).then_some((cloth, values, colours))
    };
    let (cloth, values, colours) = f.black_preset.iter().find_map(|&at| black_of(at)).ok_or_else(|| fail("Black colours"))?;
    puts.extend(each(&f.skull_preset, |at| {
        let mut puts = Vec::new();
        let s = read(at, PRESET).ok_or_else(|| fail("colour preset"))?;
        let (v, c) = (w64(&s, 0x78) as usize, w64(&s, 0x88) as usize);
        if read(v, 79 * 12).is_none() || read(c, 40 * 12).is_none() {
            return Err(fail("colour rows"));
        }
        // Fewer rows first, so the game never reads half of the old and half of the new.
        puts.extend([(at + 0x90, bytes(&[0])), (at + 0x70, bytes(&[61])), (at + 0x80, bytes(&[35]))]);
        puts.extend([(at + 16, bytes(&cloth)), (v, values.clone()), (c, colours.clone())]);
        Ok(puts)
    })?);
    Ok(puts)
}

/// Makes the skull vest. Can be done again; nothing is written if any of it isn't as expected.
pub fn prepare(f: &Found) -> Result<(), String> {
    let puts = plan(f)?;
    let mut bad = 0;
    for (n, (at, b)) in puts.iter().enumerate() {
        if !write(*at, b) || read(*at, b.len()).as_ref() != Some(b) {
            bad += 1;
            #[cfg(test)]
            eprintln!("edit {n} at {at:#x}, {} bytes", b.len());
            tracing::warn!("edit {n} at {at:#x} didn't work");
        }
    }
    tracing::info!(edits = puts.len(), bad, "vest data prepared");
    if bad == 0 { Ok(()) } else { Err("The vest's data couldn't be changed".into()) }
}

/// The look a vest's record gives now: Some(true) the skull vest, Some(false) its own, None not its record any more.
fn vest_at(at: usize, id: u32) -> Option<bool> {
    let own = VESTS.iter().find(|v| v.0 == id)?.1;
    match item(&read(at, ITEM)?)? {
        (i, SKULL_SHAPES, SKULL_PRESET) if i == id => Some(true),
        (i, VEST_SHAPES, p) if i == id && p == own => Some(false),
        _ => None,
    }
}

/// Whether all of it is still where it was found.
pub fn there(f: &Found) -> bool {
    f.missing().is_empty() && f.vests.iter().all(|&(at, id)| vest_at(at, id).is_some())
}

/// The vest that is the skull vest now.
pub fn skinned(f: &Found) -> Option<u32> {
    f.vests.iter().find(|&&(at, id)| vest_at(at, id) == Some(true)).map(|v| v.1)
}

/// Makes `wanted` the skull vest and every other vest its own again (None: all their own).
pub fn skin(f: &Found, wanted: Option<u32>) -> Result<(), String> {
    for &(at, id) in &f.vests {
        let own = VESTS.iter().find(|v| v.0 == id).map_or(0, |v| v.1);
        let (shapes, colours) = if wanted == Some(id) { (SKULL_SHAPES, SKULL_PRESET) } else { (VEST_SHAPES, own) };
        // Looked at again right before writing.
        if vest_at(at, id).is_none() || !write(at + 4, &bytes(&[shapes])) || !write(at + 36, &bytes(&[colours])) {
            return Err("The vest's data couldn't be changed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "data_tests.rs"]
pub mod tests;
