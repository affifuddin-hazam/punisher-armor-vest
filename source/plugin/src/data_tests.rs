//! On made-up copies of the game's tables, laid out as they are in the running game (stock values).
use super::*;

/// The running game, for [`the_running_game`] only.
pub static GAME: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Opens the running game (`SKULL_PID=<pid>`) to look at it from outside, only reading; its base (`SKULL_BASE=<hex>`).
pub fn running() -> usize {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
    GAME.get_or_init(|| {
        let pid = std::env::var("SKULL_PID").unwrap().parse().unwrap();
        // SAFETY: a plain call; the handle can only read.
        let h = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
        assert!(!h.is_null());
        h as usize
    });
    std::env::var("SKULL_BASE").map_or(0, |b| usize::from_str_radix(&b, 16).unwrap())
}

/// `SKULL_PID=<pid> ... --ignored`.
#[test]
#[ignore]
fn the_running_game() {
    running();
    if let Ok(base) = std::env::var("SKULL_BASE") {
        let base = usize::from_str_radix(&base, 16).unwrap();
        for (name, n) in crate::mods::natives::ALL {
            let code = read(base + n.1, 512).unwrap();
            assert_eq!(crate::mods::natives::hash_of(&code), Some(n.0), "{name}");
        }
        println!("all {} natives are the running game's", crate::mods::natives::ALL.len());
    }
    let t = std::time::Instant::now();
    let f = search(std::env::var("SKULL_EVERYWHERE").is_ok());
    println!("the store's words: {:X?}, stock {}", f.store, f.pictures());
    println!("{:?} {f:X?}\nmissing {:?}, skinned {:X?}, there {}", t.elapsed(), f.missing(), skinned(&f), there(&f));
    let puts = plan(&f).unwrap();
    let mut same = 0;
    for (n, (at, b)) in puts.iter().enumerate() {
        let now = read(*at, b.len()).unwrap();
        if now == *b {
            same += 1;
        } else {
            let k = (0..b.len()).filter(|&i| now[i] != b[i]).count();
            println!("edit {n} at {at:X}: {} bytes, {k} differ: {:02X?} -> {:02X?}", b.len(), &now[..now.len().min(16)], &b[..b.len().min(16)]);
        }
    }
    println!("{same} of {} edits are already as in the running game", puts.len());
}

struct Mem(Vec<Box<[u64]>>);
impl Mem {
    fn new() -> Mem {
        Mem(Vec::new())
    }
    /// A block of our own memory holding `b`; its address.
    fn put(&mut self, b: &[u8]) -> usize {
        let mut v = vec![0u64; b.len().div_ceil(8)].into_boxed_slice();
        for (i, c) in b.chunks(8).enumerate() {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            v[i] = u64::from_le_bytes(w);
        }
        self.0.push(v);
        self.0.last().unwrap().as_ptr() as usize
    }
}
fn set(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}

fn an_item(id: u32, shapes: u32, colours: u32, list: usize) -> Vec<u8> {
    let mut b = vec![0u8; ITEM];
    let n = if list == 0 { 0 } else { 3 };
    set(&mut b, 0, &bytes(&[id, shapes, n, n]));
    set(&mut b, 16, &(list as u64).to_le_bytes());
    set(&mut b, 24, &bytes(&[ARMOUR_SLOT, 0, 0, colours, 1]));
    b
}

/// Three shapes: (model, two fit keys, fit file, second tag).
fn shapes(m: &mut Mem, models: [u64; 3], keys: [[u8; 16]; 3], fits: [u64; 3], tag: u32) -> usize {
    let mut all = Vec::new();
    for i in 0..3 {
        let fit = m.put(&[0x7FFE_u64.to_le_bytes(), fits[i].to_le_bytes()].concat());
        let one = m.put(&[0x1A27_1DE4_u64.to_le_bytes(), (fit as u64).to_le_bytes()].concat());
        let (a, b) = (m.put(&bytes(&[0x6D47_D456, 0])), m.put(&bytes(&[tag, 0])));
        let mut t = vec![0u8; 48];
        set(&mut t, 0, &bytes(&[0x2C9C_1F84, 0, 1, 1]));
        set(&mut t, 16, &(a as u64).to_le_bytes());
        set(&mut t, 24, &bytes(&[0xD4A5_BD74, 0, 1, 1]));
        set(&mut t, 40, &(b as u64).to_le_bytes());
        let t = m.put(&t);
        let mut s = vec![0u8; SHAPE];
        set(&mut s, 0, &bytes(&[[0x44E2_1C90, 0xEACF_BA90, 0x5921_D4BE][i]]));
        set(&mut s, 8, &models[i].to_le_bytes());
        set(&mut s, 16, &0x2E67_9672_2388_9F9D_u64.to_le_bytes());
        set(&mut s, 24, &keys[i]);
        set(&mut s, 40, &bytes(&[1]));
        set(&mut s, 48, &(one as u64).to_le_bytes());
        set(&mut s, 0xA8, &(t as u64).to_le_bytes());
        set(&mut s, 0xB0, &[if i == 0 { 1 } else { 2 }, 0]);
        all.extend(s);
    }
    m.put(&all)
}

fn a_preset(m: &mut Mem, id: u32, n: (u32, u32, u32), values: &[u8], colours: &[u8]) -> Vec<u8> {
    let (v, c) = (m.put(values), m.put(colours));
    let mut b = vec![0u8; PRESET];
    set(&mut b, 0, &bytes(&[id, 0, 1, 0xA0]));
    set(&mut b, 16, &bytes(&(0..24).map(|i| id ^ i).collect::<Vec<_>>()));
    set(&mut b, 0x70, &bytes(&[n.0, n.0]));
    set(&mut b, 0x78, &(v as u64).to_le_bytes());
    set(&mut b, 0x80, &bytes(&[n.1, n.1]));
    set(&mut b, 0x88, &(c as u64).to_le_bytes());
    set(&mut b, 0x90, &bytes(&[n.2, n.2]));
    b
}

/// The whole of it, and the block the records are in.
fn world(m: &mut Mem) -> (usize, usize) {
    let (base, alt) = (0x7873_8D3C_2A10_1753, 0xD575_D181_052C_5A86);
    let models = [base, VEST_MODEL, alt];
    let (k0, k3) = ([0xE3; 16], [0x70; 16]);
    let skull = shapes(m, models, [k0, k3, k0], [1, 2, 1], 0x0B07_14D8);
    let vest = shapes(m, models, [k0, k3, k0], [1, 2, 1], 0x0B29_DF33);
    let mut colours = vec![0u8; 35 * 12];
    for (i, r) in colours.chunks_exact_mut(12).enumerate() {
        set(r, 0, &bytes(&[if (7..32).contains(&i) { 0xF574_261B } else if i < 7 { 9 } else { 0xF574_261C }, i as u32]));
        r[9] = if (14..18).contains(&i) { 4 } else { 1 };
    }
    let values: Vec<u8> = (0..61u32).flat_map(|i| bytes(&[i, i * 7, 1])).collect();
    // Room for all of it: no half-made copies are left behind in freed memory.
    let mut b = Vec::with_capacity(0x10000);
    b.resize(0x400, 0);
    let black = a_preset(m, BLACK_PRESET, (61, 35, 0), &values, &colours);
    let own = a_preset(m, SKULL_PRESET, (79, 40, 7), &bytes(&[1; 79 * 3]), &bytes(&[2; 40 * 3]));
    b.extend(black.into_iter().chain(own));
    // One the game has freed: its rows are other data now.
    b.extend(a_preset(m, SKULL_PRESET, (79, 40, 7), &[0xAA; 79 * 12], &bytes(&[2; 40 * 3])));
    for (id, list) in [(SKULL_SHAPES, skull), (VEST_SHAPES, vest), (SKULL_SHAPES, 0), (VEST_SHAPES, 0)] {
        b.extend(an_item(id, 0xEE68_E407, 0, list));
    }
    for id in SHARERS {
        b.extend(an_item(id, SKULL_SHAPES, 5, 0));
    }
    for (id, own) in VESTS {
        b.extend(an_item(id, VEST_SHAPES, own, 0));
    }
    // The model's record as the file has it, and as the game's table has it.
    let key = [MODEL.to_le_bytes(), MODEL_LO.to_le_bytes(), MODEL_HI.to_le_bytes()].concat();
    b.extend(key.iter().chain(&bytes(&[0, 1])));
    b.extend(key.iter().chain(&bytes(&[0, 0x0001_2A20])));
    // List heads, then their rows.
    let head = b.len().next_multiple_of(8);
    b.resize(head + 0x3000, 0);
    let rows = head + HEADS;
    set(&mut b, rows, &bytes(&LISTS));
    let at = m.put(&b);
    for (i, (kind, n, rows)) in [(RULES_KIND, 4, at + rows), (TAGS_KIND, 2, at + rows + 16)].into_iter().enumerate() {
        assert!(write(at + head + 24 * i, &bytes(&[kind, 0, n, n])));
        assert!(write(at + head + 24 * i + 16, &(rows as u64).to_le_bytes()));
    }
    (at, b.len())
}

fn found(at: usize, n: usize) -> Found {
    let mut f = Found::default();
    find_in(&read(at, n).unwrap(), at, n, &firsts(), &mut f);
    f
}

/// Searches this very process, its own buffers included. Alone in the process: `--ignored in_its_own_process`.
#[test]
#[ignore]
fn in_its_own_process() {
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let all = || search_in(0x1_0000, 0x7FFF_FFFE_0000, false);
    // Other finds are the test's own leftovers in freed memory; what counts: none in a buffer of the search's.
    for _ in 0..20 {
        let f = all();
        assert_eq!(f.missing(), Vec::<&str>::new());
        assert!(f.lists.iter().any(|a| (at..at + n).contains(a)));
        let f8 = f.vests.iter().filter(|v| (at..at + n).contains(&v.0)).count();
        assert_eq!(f8, 8);
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        for v in &f.vests {
            // The buffers are freed by now: what was found must still be there.
            let ok = unsafe { VirtualQueryEx(process(), v.0 as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0;
            assert!(ok && info.State == MEM_COMMIT, "{:X} was in a buffer", v.0);
        }
    }
}

#[test]
fn makes_the_skull_vest_from_the_games_own_data() {
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let f = found(at, n);
    assert_eq!(f.missing(), Vec::<&str>::new());
    assert_eq!((f.class.len(), f.lists.len(), f.skull_shapes.len(), f.vest_shapes.len(), f.sharers.len(), f.vests.len()), (2, 1, 1, 1, 3, 8));
    prepare(&f).unwrap();
    // The model's record.
    assert_eq!(words(&read(f.lists[0], 40).unwrap()), VEST_LISTS);
    assert!(f.class.iter().all(|&a| read(a, 1).unwrap() == [ARMOUR_CLASS]));
    assert_eq!(words(&read(rules_count(f.lists[0]).unwrap(), 8).unwrap()), [3, 4]);
    // Shapes: our model everywhere, fitted as the vest's middle shape.
    let list = |at: usize| w64(&read(at + 16, 8).unwrap(), 0) as usize;
    let s = read(list(f.skull_shapes[0]), 3 * SHAPE).unwrap();
    for (i, s) in s.chunks_exact(SHAPE).enumerate() {
        assert_eq!((w64(s, 8), &s[24..40]), (MODEL, &[0x70u8; 16][..]));
        let one = read(w64(s, 48) as usize, 16).unwrap();
        assert_eq!(w64(&read(w64(&one, 8) as usize, 16).unwrap(), 8), 2);
        let tag = read(w64(s, 0xA8) as usize + 40, 8).unwrap();
        assert_eq!(w32(&read(w64(&tag, 0) as usize, 4).unwrap(), 0), if i == 0 { 0x0B07_14D8 } else { 0x0B29_DF33 });
    }
    // The vests' own shapes are untouched.
    let v = read(list(f.vest_shapes[0]), 3 * SHAPE).unwrap();
    assert_eq!([w64(&v, 8), w64(&v, SHAPE + 8)], [0x7873_8D3C_2A10_1753, VEST_MODEL]);
    assert!(f.sharers.iter().all(|&a| w32(&read(a, 8).unwrap(), 4) == VEST_SHAPES));
    // Colours: Black's, four skull rows white.
    let p = read(f.skull_preset[0], PRESET).unwrap();
    assert_eq!([w32(&p, 0x70), w32(&p, 0x80), w32(&p, 0x90), w32(&p, 32)], [61, 35, 0, 0x538F_C723]);
    let c = read(w64(&p, 0x88) as usize, 35 * 12).unwrap();
    let count = |v: [u8; 4]| c.chunks_exact(12).filter(|r| r[4..8] == v).count();
    assert_eq!((count([0xFF; 4]), count([0x1C, 0x1C, 0x1C, 0xFF])), (4, 21));
    assert_eq!(f.skull_preset.len(), 1);
    // Found again and done again (a plugin reload): the same.
    let before = read(at, n).unwrap();
    let again = found(at, n);
    assert_eq!(again, f);
    prepare(&again).unwrap();
    assert_eq!(read(at, n).unwrap(), before);
}

#[test]
fn one_vest_at_a_time_and_back() {
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let f = found(at, n);
    let before = read(at, n).unwrap();
    assert_eq!(skinned(&f), None);
    for (id, _) in VESTS {
        skin(&f, Some(id)).unwrap();
        assert_eq!(skinned(&f), Some(id));
        assert!(there(&f));
        assert_eq!(found(at, n).vests, f.vests);
    }
    skin(&f, None).unwrap();
    assert_eq!(read(at, n).unwrap(), before);
}

#[test]
fn nothing_is_written_when_something_is_off() {
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let f = found(at, n);
    // Another colour table than the Black vest's.
    let p = read(f.black_preset[0], PRESET).unwrap();
    assert!(write(w64(&p, 0x88) as usize + 14 * 12 + 9, &[1]));
    let before = read(at, n).unwrap();
    assert!(prepare(&f).is_err());
    assert_eq!(read(at, n).unwrap(), before);
    assert!(there(&f));
    assert!(write(f.vests[0].0 + 4, &bytes(&[7])));
    assert!(!there(&f));
    assert!(skin(&f, Some(f.vests[0].1)).is_err());
}

/// The store's words say where and how long the two pictures the plugin answers are.
#[test]
fn the_pictures_are_only_ours_in_the_games_own_store() {
    let place = |w: u64| (w & 0xFF_FFFF) << 8;
    let ours = STORE.map(|[w, next]| (place(!w), (place(!next) - place(!w) - (!w >> 52)) as u32, (!w >> 26) & 0xF));
    assert_eq!(ours.map(|o| (o.0, o.1)), crate::picture::places());
    assert!(ours.iter().all(|o| o.2 == 8));
    let table = |change: u64| [1, !STORE[0][0], !STORE[0][1], 2, 3, !STORE[1][0] ^ change, !STORE[1][1], 4].iter().flat_map(|w: &u64| w.to_le_bytes()).collect::<Vec<_>>();
    let look = |b: &[u8]| {
        let mut f = Found::default();
        find_in(b, 0x1000, b.len(), &firsts(), &mut f);
        f
    };
    let f = look(&table(0));
    assert_eq!(f.store, [(0x1008, 0), (0x1028, 1)]);
    assert!(f.pictures());
    // Built anew by another mod: a picture is elsewhere.
    assert!(!look(&table(0x100)).pictures() && !Found::default().pictures());
}

/// The game's memory is not in the same place on every PC: 1.0.0 stopped at 128 GB and never said so.
#[test]
fn data_far_up_in_the_games_memory_is_found() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree};
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let b = read(at, n).unwrap();
    for place in [0x30_0000_0000_usize, 0xF0_0000_0000] {
        // SAFETY: new memory of our own at a free place, freed below.
        let far = unsafe { VirtualAlloc(place as *const _, n, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        assert_eq!(far, place);
        assert!(write(far, &b));
        let there = |at: &usize| (far..far + n).contains(at);
        // Copied as it is, its heads point at the first one's lists: old data, not to be taken.
        assert!(!search(false).lists.iter().any(there));
        point_at_itself(at, far, n);
        let f = search(false);
        assert!(f.lists.iter().any(there) && f.vests.iter().filter(|v| there(&v.0)).count() == 8);
        assert_eq!(f.missing(), Vec::<&str>::new());
        assert!(!search_in(0x1_0000_0000, 0x20_0000_0000, false).lists.iter().any(there));
        // SAFETY: what was made above.
        unsafe { VirtualFree(far as *mut _, 0, MEM_RELEASE) };
    }
}

/// Old copies the game has freed don't keep the good one from being used.
#[test]
fn a_bad_copy_is_left_alone() {
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let mut f = found(at, n);
    let good = plan(&f).unwrap();
    // The lists without their heads, a shape list and presets that lead nowhere.
    let bad = m.put(&vec![0u8; 0x4000]) + 0x2000;
    for list in [&mut f.lists, &mut f.skull_shapes, &mut f.vest_shapes, &mut f.skull_preset, &mut f.black_preset] {
        list.insert(0, bad);
    }
    assert_eq!(plan(&f).unwrap(), good);
    f.lists.truncate(1);
    assert!(plan(&f).is_err());
}

/// The heads in the copy at `far` of the world at `at`: at its own rows.
fn point_at_itself(at: usize, far: usize, n: usize) {
    let rows = found(at, n).lists[0] - at;
    for (i, more) in [(0, 0), (24, 16)] {
        assert!(write(far + rows - HEADS + i + 16, &((far + rows + more) as u64).to_le_bytes()));
    }
}

/// A search is of the whole process: these take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn further_up_only_when_looked_for_everywhere() {
    use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree};
    let _turn = TURN.lock().unwrap();
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    // SAFETY: new memory of our own at a free place, freed below.
    let far = unsafe { VirtualAlloc(0x180_0000_0000_usize as *const _, n, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
    assert_eq!(far, 0x180_0000_0000);
    assert!(write(far, &read(at, n).unwrap()));
    point_at_itself(at, far, n);
    assert!(!search(false).lists.iter().any(|a| (far..far + n).contains(a)));
    let f = search(true);
    assert!(f.lists.iter().any(|a| (far..far + n).contains(a)));
    assert!(f.missing().is_empty());
    // SAFETY: what was made above.
    unsafe { VirtualFree(far as *mut _, 0, MEM_RELEASE) };
}

#[test]
fn mapped_memory_counts_but_never_a_file() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFileEx, UnmapViewOfFile};
    let _turn = TURN.lock().unwrap();
    let mut m = Mem::new();
    let (at, n) = world(&mut m);
    let path = std::env::temp_dir().join(format!("skull-vest-test-{}", std::process::id()));
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
    file.set_len(n as u64).unwrap();
    for (handle, counts) in [(INVALID_HANDLE_VALUE, true), (file.as_raw_handle() as HANDLE, false)] {
        // SAFETY: a section of our own, mapped at a free place, taken away below.
        unsafe {
            let section = CreateFileMappingW(handle, std::ptr::null(), PAGE_READWRITE, 0, n as u32, std::ptr::null());
            let far = 0x40_0000_0000_usize;
            let view = MapViewOfFileEx(section, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, n, far as *const _);
            assert_eq!(view.Value as usize, far);
            assert!(write(far, &read(at, n).unwrap()));
            point_at_itself(at, far, n);
            let there = |f: Found| f.lists.iter().any(|a| (far..far + n).contains(a));
            assert!(!there(search(false)));
            assert_eq!(there(search(true)), counts);
            UnmapViewOfFile(view);
            CloseHandle(section);
        }
    }
    drop(file);
    let _ = std::fs::remove_file(path);
}

#[test]
fn lists_another_mod_has_changed_are_known_by_their_heads() {
    let mut m = Mem::new();
    let mut b = vec![0u8; 0x5000];
    let key = [MODEL.to_le_bytes(), MODEL_LO.to_le_bytes(), MODEL_HI.to_le_bytes()].concat();
    set(&mut b, 0x40, &key);
    set(&mut b, 0x40 + 28, &bytes(&[1]));
    let rows = 0x40 + 28 + CLASS_TO_LISTS;
    let mut changed = LISTS;
    changed[4] = 0x1234_5678;
    set(&mut b, rows, &bytes(&changed));
    let at = m.put(&b);
    for (i, (kind, n, more)) in [(RULES_KIND, 4, 0), (TAGS_KIND, 2, 16)].into_iter().enumerate() {
        assert!(write(at + rows - HEADS + 24 * i, &bytes(&[kind, 0, n, n])));
        assert!(write(at + rows - HEADS + 24 * i + 16, &((at + rows + more) as u64).to_le_bytes()));
    }
    let mut f = found(at, b.len());
    assert!(f.lists.is_empty() && f.class == [at + 0x40 + 28]);
    settle(&mut f);
    assert_eq!(f.lists, [at + rows]);
    // No heads there: nothing is taken for them.
    assert!(write(at + rows - HEADS, &[0; 4]));
    let mut f = found(at, b.len());
    settle(&mut f);
    assert!(f.lists.is_empty());
}
