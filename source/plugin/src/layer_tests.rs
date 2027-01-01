use super::*;
use std::sync::Mutex;

#[repr(C)]
#[derive(Debug, Clone, PartialEq)]
struct Stream {
    _0: [u32; 3],
    memory: u32,
    _1: [u64; 12],
}

#[repr(C)]
struct File {
    _0: [u64; 4],
    table: *const u64,
    entries: u32,
    _1: [u32; 9],
}

/// What a method was called with: which one, its arguments, whether the stream was one from memory just then.
type Call = (&'static str, [u64; 8], u32);
static CALLS: Mutex<Vec<Call>> = Mutex::new(Vec::new());
static ONE: Mutex<()> = Mutex::new(());

extern "system" fn piece(device: u64, stream: *mut Stream, from: u64, at: u64, to: u64, further: u64, word: u64, kind: u8) -> u64 {
    let aligned = std::hint::black_box([0u128; 2]);
    assert_eq!(&raw const aligned as usize % 16, 0);
    // SAFETY: the test's stream.
    CALLS.lock().unwrap().push(("piece", [device, stream as u64, from, at, to, further, word, kind.into()], unsafe { (*stream).memory }));
    1
}
extern "system" fn part(device: u64, stream: *mut Stream, file: *const File, at: u64, to: u64, further: u64, bytes: u64) -> u64 {
    // SAFETY: as above.
    CALLS.lock().unwrap().push(("part", [device, stream as u64, file as u64, at, to, further, bytes, 0], unsafe { (*stream).memory }));
    7
}

fn table() -> Vec<u64> {
    let mut words = vec![0x55; WORDS as usize];
    for (at, w) in WORD.iter().zip(stock_words()) {
        words[*at..at + 2].copy_from_slice(&w);
    }
    words
}

#[test]
fn answers_the_two_pictures_from_memory_and_nothing_else() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let pictures: [Box<[u8; SIZE]>; 2] = [Box::new([0xA1; SIZE]), Box::new([0xB2; SIZE])];
    let (at, notes) = method(part as *const () as usize, piece as *const () as usize, [&pictures[0], &pictures[1]]).unwrap();
    // SAFETY: the method takes what `part` takes.
    let ask: extern "system" fn(u64, *mut Stream, *const File, u64, u64, u64, u64) -> u64 = unsafe { std::mem::transmute(at) };
    let mut stream = Stream { _0: [1, 2, 3], memory: 0, _1: [9; 12] };
    let was = stream.clone();
    let s = &raw mut stream;
    // SAFETY: our stream.
    let from_memory = |on: u32| unsafe { (&raw mut (*s).memory).write(on) };
    let words = table();
    let file = File { _0: [4; 4], table: words.as_ptr(), entries: WORDS, _1: [0; 9] };
    let size = SIZE as u64;
    assert!(notes.seen().is_none());
    // The two, exactly.
    for (i, p) in pictures.iter().enumerate() {
        assert_eq!(ask(11, s, &file, AT[i], 0x7000, 0x30, size), 1);
        let (what, got, memory) = CALLS.lock().unwrap().pop().unwrap();
        assert_eq!((what, memory), ("piece", 1));
        assert_eq!(got, [11, s as u64, got[2], 0, 0x7000, 0x30, 0x0000_0100_0001_0000, 4]);
        assert_eq!(read(got[2] as usize, SIZE).unwrap(), p.as_slice());
        assert!(CALLS.lock().unwrap().is_empty() && notes.reads[i].load(Ordering::Relaxed) == 1);
        // SAFETY: our stream.
        assert_eq!(unsafe { &*s }, &was, "the stream is one from files again");
    }
    assert_eq!(notes.seen(), Some(words.as_ptr() as u64));
    let passes = |file: &File, at: u64, bytes: u64| {
        assert_eq!(ask(12, s, file, at, 0x8000, 0x40, bytes), 7);
        let got = CALLS.lock().unwrap().pop().unwrap();
        assert_eq!(got, ("part", [12, s as u64, &raw const *file as u64, at, 0x8000, 0x40, bytes, 0], got.2));
        assert!(got.2 <= 1);
        assert!(CALLS.lock().unwrap().is_empty());
    };
    // Its neighbours pass as they are, and are not counted.
    for at in AT {
        for (at, bytes) in [(at - size, size), (at + size, size), (0, 0x1000), (at - 0x1000, 0x1000)] {
            passes(&file, at, bytes);
        }
    }
    assert_eq!(notes.others.load(Ordering::Relaxed), 0);
    // Parts of them pass too, but are counted.
    let mut n = 0;
    for at in AT {
        for (at, bytes) in [(at, size / 2), (at, size * 2), (at - 0x1000, size), (at + 0x1000, 0x1000), (at - size, size * 3)] {
            passes(&file, at, bytes);
            n += 1;
            assert_eq!(notes.others.load(Ordering::Relaxed), n);
        }
        from_memory(1);
        passes(&file, at, size);
        from_memory(0);
        n += 1;
        assert_eq!(notes.others.load(Ordering::Relaxed), n);
    }
    // Another file, a store another mod has made anew, one that isn't packed.
    notes.table.store(0, Ordering::Relaxed);
    for at in AT {
        passes(&File { entries: WORDS - 1, ..file }, at, size);
        passes(&File { table: std::ptr::null(), entries: 0, ..file }, at, size);
        for i in [WORD[0], WORD[0] + 1, WORD[1], WORD[1] + 1] {
            let mut other = table();
            other[i] += 1;
            passes(&File { table: other.as_ptr(), ..file }, at, size);
        }
    }
    assert!(notes.seen().is_none() && notes.others.load(Ordering::Relaxed) == n);
    assert_eq!(notes.reads.each_ref().map(|r| r.load(Ordering::Relaxed)), [1, 1]);
}

/// The table's words, sizes and pictures against the game's own file.
#[test]
fn the_places_are_those_of_the_games_file() {
    let Ok(mut file) = std::fs::File::open(r"C:\GameData\ttdb\ui\ttdb_ui.ttpf") else { return };
    let mut head = vec![0; 16 + WORDS as usize * 8];
    std::io::Read::read_exact(&mut file, &mut head).unwrap();
    assert_eq!(u32::from_le_bytes(head[4..8].try_into().unwrap()), WORDS);
    let word = |i: usize| u64::from_le_bytes(head[16 + i * 8..24 + i * 8].try_into().unwrap());
    let first = |w: u64| (w >> 30 & 0x3F_FFFF) * 4096;
    for i in 0..2 {
        assert_eq!([word(WORD[i]), word(WORD[i] + 1)], stock_words()[i]);
        assert_eq!((first(word(WORD[i])), first(word(WORD[i] + 1)) - AT[i]), (AT[i], SIZE as u64));
    }
}

/// Windows can walk the stack from inside the layer's method: it knows ours.
#[test]
fn windows_knows_the_frame() {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let empty = Box::new([0; SIZE]);
    let (at, _) = method(part as *const () as usize, piece as *const () as usize, [&empty, &empty]).unwrap();
    let mut base = 0u64;
    // SAFETY: a lookup of an address in our page.
    let found = |o: usize| {
        let mut b = 0u64;
        let e = unsafe { RtlLookupFunctionEntry((at + o) as u64, &mut b, std::ptr::null_mut()) };
        (!e.is_null()).then(|| unsafe { ((*e).BeginAddress as usize, (*e).EndAddress as usize, (*e).Anonymous.UnwindData as usize, b) })
    };
    // SAFETY: the marks around the method.
    let bytes = unsafe { (&raw const skull_vest_part_end).offset_from_unsigned(&raw const skull_vest_part) };
    let inside = (0..bytes).filter_map(|o| found(o).map(|f| (o, f))).collect::<Vec<_>>();
    let (first, (begin, end, unwind, b)) = inside[0];
    base += b;
    assert_eq!((first, inside.len(), base), (begin, end - begin, at as u64));
    let code = read(at + begin, end - begin).unwrap();
    assert_eq!(code[..5], [0x53, 0x48, 0x83, 0xEC, 0x40], "push rbx; sub rsp, 40h");
    assert_eq!(*code.last().unwrap(), 0xC3);
    assert_eq!(unwind % 4, 0);
    assert_eq!(read(at + unwind, 8).unwrap(), [1, 5, 2, 0, 5, 0x72, 1, 0x30]);
}

/// A game with such a layer, as far as this needs one: the memory from its base on. Alone (`--ignored`), for the hook is one
/// for the whole process.
#[test]
#[ignore = "alone in its process"]
fn a_whole_game_with_such_a_layer() {
    use crate::picture::{self, State};
    const TABLE: usize = 0xABB_75A0;
    // SAFETY: addresses of our own; memory behind the pages written below.
    let base = unsafe { VirtualAlloc(std::ptr::null(), 0xAC0_0000, MEM_RESERVE, PAGE_READWRITE) } as usize;
    assert_ne!(base, 0);
    let put = |at: usize, bytes: &[u8]| unsafe {
        assert!(!VirtualAlloc((base + at) as *const _, bytes.len(), MEM_COMMIT, PAGE_READWRITE).is_null());
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), (base + at) as *mut u8, bytes.len());
    };
    let jump = |to: usize| [&[0xFF, 0x25, 0, 0, 0, 0][..], &(to as u64).to_le_bytes()].concat();
    let own = [&PART_BEGINS[..], &[0; 8]].concat();
    put(PART, &own);
    put(PART_SLOT, &((base + PART) as u64).to_le_bytes());
    put(PIECE_SLOT, &((base + PIECE) as u64).to_le_bytes());
    // The items' table: one row, the skull vest's, with the two pictures both vests have.
    let mut pics = [0x992E_403A_2CD3_17E5u64, 1, 2, 0xDA39_4E71_B7CC_7210, 3, 4];
    let green = pics;
    let mut row = [0u8; 48];
    row[..4].copy_from_slice(&crate::data::SKULL_VEST.to_le_bytes());
    row[0x20..0x28].copy_from_slice(&(pics.as_mut_ptr() as u64).to_le_bytes());
    row[0x28] = 2;
    let mut items = [0u64; 0x24];
    (items[0x22], items[0x23]) = (row.as_ptr() as u64, 1);
    put(TABLE, &(items.as_ptr() as u64).to_le_bytes());
    let now = || read_u64(&raw const pics as usize).unwrap();
    // The game as it is, without a layer: nothing is watched.
    assert!(!there(base) && picture::watch(base).is_none() && picture::watched().is_none());
    // With one: the methods' first bytes lead to the layer's.
    put(PART, &jump(part as *const () as usize));
    put(PIECE, &jump(piece as *const () as usize));
    let mut was = 0;
    // SAFETY: the page both are in.
    assert_ne!(unsafe { VirtualProtect((base + PIECE) as *const _, 0x200, PAGE_EXECUTE_READ, &mut was) }, 0);
    assert!(there(base));
    // Watched, but the store wasn't read yet: the vest stays green, even if the words are found elsewhere.
    assert_eq!(picture::watch(base), Some(false));
    assert_eq!((picture::set(base, true), now()), (State::Own, green[0]));
    let ask = |at: u64, bytes: u64, words: &[u64]| {
        let mut stream = Stream { _0: [0; 3], memory: 0, _1: [0; 12] };
        let file = File { _0: [0; 4], table: words.as_ptr(), entries: words.len() as u32, _1: [0; 9] };
        // SAFETY: whatever the engine's table holds now, called as the engine does.
        let f: extern "system" fn(u64, *mut Stream, *const File, u64, u64, u64, u64) -> u64 = unsafe { std::mem::transmute(read_u64(base + PART_SLOT).unwrap() as usize) };
        f(1, &mut stream, &file, at, 2, 3, bytes);
        let (what, args, _) = CALLS.lock().unwrap().pop().unwrap();
        (what, args)
    };
    let (words, mut other) = (table(), table());
    other[WORD[1]] ^= 1;
    // Another mod's store: still green.
    assert_eq!(ask(0x5000, 0x1000, &other).0, "part");
    assert_eq!((picture::set(base, true), now()), (State::Own, green[0]));
    // Any read of the game's own: from the next look on it is ours.
    assert_eq!(ask(0x5000, 0x1000, &words).0, "part");
    assert_eq!((picture::set(base, false), now()), (State::Ours, 0x1829_CDCD_C46C_A59A));
    assert_eq!(picture::reads(), [0, 0]);
    for i in 0..2 {
        let (what, args) = ask(AT[i], SIZE as u64, &words);
        let art: [&[u8]; 2] = [include_bytes!("../art/wheel.bin"), include_bytes!("../art/wheel-grey.bin")];
        assert_eq!(what, "piece");
        assert!(read(args[2] as usize, SIZE).unwrap() == art[i]);
    }
    assert_eq!((picture::reads(), picture::watched()), ([1, 1], Some((words.as_ptr() as u64, 0))));
    assert_eq!(picture::set(base, false), State::Ours);
    // Read in a way we don't know: green again, and it stays so.
    assert_eq!(ask(AT[0], SIZE as u64 / 2, &words).0, "part");
    assert_eq!((picture::set(base, true), now()), (State::Own, green[0]));
    assert_eq!(picture::set(base, true), State::Own);
    // Unloaded: the engine's table is as it was.
    assert_eq!(picture::end(base), State::Own);
    assert_eq!((read_u64(base + PART_SLOT), pics), (Some((base + PART) as u64), green));
    assert_eq!(picture::set(base, true), State::Own);
    assert_eq!(read_u64(base + PART_SLOT), Some((base + PART) as u64));
}
