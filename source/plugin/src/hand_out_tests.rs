//! The vest handed out from start to end, with the game's commands stood in for: they answer from a pretend inventory.
//! Alone in its process, because the plugin keeps where the game is once and for all.

use std::sync::Mutex;

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

use super::*;
use crate::mods::natives::{self as n, Native};
use crate::wear::tests::Pretend;

const SKULL: u32 = data::SKULL_VEST;
const LOCKER: u32 = 0x1D9B_C810;
const MALE_BODY: u32 = 0x28B9_713F;

struct Game {
    has: Pretend,
    inventory: i32,
    /// Where a vest that is added goes; None: the game doesn't take it.
    puts: Option<u32>,
    added: usize,
}
static GAME: Mutex<Option<Game>> = Mutex::new(None);

/// A command's arguments and its answer.
type Slots = (*mut u64, *mut u64);
fn game<R>(call: *mut Slots, f: impl FnOnce(&mut Game, &[u64], &mut u64) -> R) -> R {
    let mut g = GAME.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the plugin's own call: 32 arguments and four answers.
    unsafe { f(g.as_mut().unwrap(), std::slice::from_raw_parts((*call).0, 32), &mut *(*call).1) }
}
unsafe fn give_record(to: u64, r: &[u64; 16]) {
    unsafe { (to as *mut [u64; 16]).write(*r) }
}

extern "C" fn nothing(call: *mut Slots) {
    unsafe { *(*call).1 = 0 }
}
extern "C" fn yes(call: *mut Slots) {
    unsafe { *(*call).1 = 1 }
}
extern "C" fn jason(call: *mut Slots) {
    unsafe { *(*call).1 = u64::from(wear::JASON) }
}
extern "C" fn armour_kept(call: *mut Slots) {
    unsafe { *(*call).1 = u64::from(150f32.to_bits()) }
}
extern "C" fn inventory(call: *mut Slots) {
    game(call, |g, _, out| *out = u64::from(g.inventory as u32));
}
extern "C" fn guid_from_item(call: *mut Slots) {
    game(call, |g, a, out| {
        // Not two arguments after the inventory but one GUID by its address, then the item and the slot.
        let at = g.has.records.iter().position(|r| (r.0, r.1) == (a[2] as u32, a[3] as u32));
        *out = u64::from(at.is_some());
        if let Some(at) = at {
            unsafe { (a[4] as *mut [u64; 2]).write([at as u64 + 1, 0]) }
        }
    });
}
extern "C" fn item(call: *mut Slots) {
    game(call, |g, a, out| {
        let guid = unsafe { *(a[1] as *const u64) };
        *out = u64::from((1..=g.has.records.len() as u64).contains(&guid));
        if *out == 1 {
            unsafe { give_record(a[2], g.has.get(guid - 1).words()) }
        }
    });
}
extern "C" fn item_child(call: *mut Slots) {
    game(call, |g, a, out| {
        let guid = unsafe { *(a[1] as *const [u64; 2]) };
        let c = g.has.child(guid, a[2] as u32);
        *out = u64::from(c.is_some());
        if let Some(c) = c {
            unsafe { give_record(a[3], c.words()) }
        }
    });
}
extern "C" fn add_item(call: *mut Slots) {
    game(call, |g, a, out| {
        let word = |at: usize| unsafe { ((a[1] as usize + at) as *const u32).read() };
        let (item, parent, slot) = (word(0x24), u64::from(word(0x2C)), word(0x3C));
        assert_eq!((item, slot), (SKULL, wear::ARMOUR_ON_HIM));
        g.added += 1;
        if let Some(slot) = g.puts {
            g.has.put(Some(parent - 1), item, slot);
        }
        *out = 917_504;
    });
}

/// An image with a jump to each of these where the plugin calls it.
fn image() {
    let own: [(Native, extern "C" fn(*mut Slots)); 9] = [
        (n::PERSCHAR_HASH_OF_PED, jason),
        (n::IS_PED_MALE, yes),
        (n::STORED_ARMOUR_ON_PART, armour_kept),
        (n::INVENTORY_ID_OF_PED, inventory),
        (n::INVENTORY_GUID_FROM_ITEM, guid_from_item),
        (n::INVENTORY_ITEM, item),
        (n::INVENTORY_ITEM_CHILD, item_child),
        (n::INVENTORY_ADD_ITEM, add_item),
        (n::OUTFIT_NEW, nothing),
    ];
    // SAFETY: memory of our own; a handler's place gets `mov rax, f; jmp rax`.
    unsafe {
        let base = VirtualAlloc(std::ptr::null(), 0xC00_0000, MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
        assert!(base != 0);
        for (_, native) in n::ALL {
            assert!(!VirtualAlloc((base + native.1) as _, 16, MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
            let f = own.iter().find(|o| o.0 == *native).map_or(nothing as extern "C" fn(*mut Slots), |o| o.1);
            let mut code = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
            code[2..10].copy_from_slice(&(f as usize as u64).to_le_bytes());
            ((base + native.1) as *mut [u8; 12]).write(code);
        }
        n::pretend(base);
    }
}

/// The body every wardrobe holds, then `clothes` of them, and as many again and more for Lucia.
fn both(clothes: usize) -> Pretend {
    let mut p = Pretend::new().with(2, MALE_BODY, 1).with(2, 0x63EE_BFA8, wear::ARMOUR_ON_HIM).clothes(2, clothes);
    let lucia = p.put(Some(0), 0x4F31_C2D3, 2);
    let hers = p.put(Some(lucia), 0x350B_CC77, 0x3DAB_BFA7);
    p.clothes(hers, clothes + 100)
}
fn load(has: Pretend, puts: Option<u32>) -> Plugin {
    *GAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(Game { has, inventory: 7, puts, added: 0 });
    Plugin::new(true)
}
fn state() -> (usize, Vec<u32>) {
    let g = GAME.lock().unwrap();
    let g = g.as_ref().unwrap();
    (g.added, g.has.records.iter().filter(|r| r.0 == SKULL).map(|r| r.1).collect())
}
fn said(p: &mut Plugin) -> String {
    p.notice.take().map_or(String::new(), |n| n.text.into_string().unwrap())
}
const YOU: Guid = Guid { low: 5, high: 6 };
const ON_HIM: u32 = wear::ARMOUR_ON_HIM;

#[test]
#[ignore = "alone in its process"]
fn the_vest_is_handed_out() {
    image();
    // Issue 2: every piece of clothing there is, the vest among it. Nothing to give, nothing to say, looked after.
    let mut p = load(both(3800).with(2, SKULL, ON_HIM), Some(ON_HIM));
    p.hand_out(YOU);
    assert_eq!((state(), said(&mut p), p.owned, p.vests), ((0, vec![ON_HIM]), String::new(), true, None));

    // As much, without the vest: he gets one, once.
    let mut p = load(both(3800), Some(ON_HIM));
    p.hand_out(YOU);
    assert_eq!((state(), p.owned, p.vests), ((1, vec![ON_HIM]), true, None));
    assert_eq!(said(&mut p), "Skull vest added: pick it in the item wheel's vest spot");
    // The next load finds it.
    p.given = false;
    p.hand_out(YOU);
    assert_eq!((state(), said(&mut p)), ((1, vec![ON_HIM]), String::new()));

    // A usual wardrobe, and one longer than 1.0.2 looked.
    for clothes in [300, 5000, 9000] {
        let mut p = load(both(clothes), Some(ON_HIM));
        p.hand_out(YOU);
        assert_eq!((state(), p.owned), ((1, vec![ON_HIM]), true), "{clothes}");
        let mut p = load(both(clothes).with(2, SKULL, ON_HIM), Some(ON_HIM));
        p.hand_out(YOU);
        assert_eq!((state(), p.owned), ((0, vec![ON_HIM]), true), "{clothes}");
    }

    // The game puts each in a locker: never more than two there.
    let mut p = load(both(300), Some(LOCKER));
    for (loads, message) in ["Skull vest added, but the game put it in a locker", "Skull vest added, but the game put it in a locker", "Skull vest: it's in a locker, not on Jason (see SkullVest.log)"].iter().enumerate() {
        p.given = false;
        p.hand_out(YOU);
        assert_eq!((state().0, said(&mut p).as_str(), p.owned), ((loads + 1).min(2), *message, false));
    }

    // The game doesn't take it: asked for once.
    let mut p = load(both(300), None);
    p.hand_out(YOU);
    assert_eq!((state(), said(&mut p).as_str()), ((1, vec![]), "Skull vest: the game didn't take it (see SkullVest.log)"));
    p.hand_out(YOU);
    assert_eq!(state().0, 1);

    // His wardrobe isn't found, but the vest is on him.
    let mut lost = both(300).with(2, SKULL, ON_HIM);
    lost.records.iter_mut().filter(|r| r.0 == 0x350B_CC77).for_each(|r| r.1 = 1);
    let mut p = load(lost, Some(ON_HIM));
    p.hand_out(YOU);
    assert_eq!((state().0, p.owned, p.why), (0, true, Some(wear::Unread::NoWardrobe)));

    // Can't be told: nothing given, said once, asked for less often from then on.
    for (has, inventory, message) in [
        (both(300), -1, "Skull vest: what Jason owns can't be read (see SkullVest.log)"),
        (both(16_000), 7, "Skull vest: Jason owns more than the mod can look through (see SkullVest.log)"),
    ] {
        let mut p = load(has, Some(ON_HIM));
        GAME.lock().unwrap().as_mut().unwrap().inventory = inventory;
        let mut heard = Vec::new();
        for _ in 0..14 {
            p.hand_out(YOU);
            heard.push(said(&mut p));
        }
        assert_eq!(heard.iter().filter(|h| !h.is_empty()).collect::<Vec<_>>(), [message]);
        assert_eq!((state(), heard[11].is_empty()), ((0, vec![]), false));
        assert!(p.vests.unwrap() > Instant::now() + Duration::from_secs(50));
    }
}
