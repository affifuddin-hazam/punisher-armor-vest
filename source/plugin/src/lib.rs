//! Skull Vest, a ViceHook plugin (`.asi`) for GTA VI 1.0.2.1: a black armour vest with a worn white skull for Jason.
//! The models are loose files (made on the player's PC by SkullVestSetup.exe, read by vicerpf's mod loader); this
//! plugin sets up the vest's colours and fit in memory, gives it to Jason once and lets the item wheel's vest spot have
//! several vests: he picks it there, like a hat.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

mod armour;
mod data;
mod give;
mod layer;
mod mods;
mod picture;
mod vh;
mod wear;
mod wheel;

use mods::natives::{self, Guid, native};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleExW,
    GetModuleHandleW, GetProcAddress,
};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::{CreateMutexW, CreateThread, GetCurrentProcessId, Sleep};

const NAME: &str = "SkullVest";
static MODULE: AtomicIsize = AtomicIsize::new(0);
static ONE: AtomicIsize = AtomicIsize::new(0);
static REGISTERED: AtomicBool = AtomicBool::new(false);
/// What was found and set up in the game's data.
static READY: Mutex<Option<data::Found>> = Mutex::new(None);

/// The folder this plugin was put in (ViceHook answers with the mods folder for its copies).
fn plugin_dir() -> PathBuf {
    let mut buf = [0u16; 520];
    // SAFETY: our own module and buffer.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Relaxed) as HMODULE, buf.as_mut_ptr(), buf.len() as u32) };
    PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])).parent().map(PathBuf::from).unwrap_or_default()
}

/// `SkullVest\SkullVest.ini`, for testing only: `check = 0` leaves out whether the model files were loaded.
fn checks(text: &str) -> bool {
    !text.lines().filter_map(|l| l.split(';').next()?.split_once('=')).any(|(name, value)| (name.trim(), value.trim()) == ("check", "0"))
}

/// How the mod loader lists a loose file (`vicerpf_stream_files`).
#[repr(C)]
#[derive(Clone, Copy)]
struct StreamFile {
    name: [u8; 256],
    hash: u32,
    kind: u32,
    key: u64,
    index: u32,
    flags: u32,
}

/// Whether the game has our three models in place of its own; why not.
fn models() -> Result<(), &'static str> {
    const OLD: &str = "Skull vest: needs vicerpf's mod loader 0.2.5 or newer (vicerpf_mods.dll)";
    let name: Vec<u16> = "vicerpf_mods.dll".encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated names; the export has this signature in the loader's README.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module.is_null() {
            return Err(OLD);
        }
        let Some(f) = GetProcAddress(module, c"vicerpf_stream_files".as_ptr().cast()) else { return Err(OLD) };
        let list: extern "C" fn(*mut StreamFile, u32) -> u32 = std::mem::transmute(f);
        let n = list(std::ptr::null_mut(), 0).min(65536);
        let mut files = vec![StreamFile { name: [0; 256], hash: 0, kind: 0, key: 0, index: 0, flags: 0 }; n as usize];
        let n = list(files.as_mut_ptr(), n).min(n) as usize;
        let have = |key: u64| files[..n].iter().any(|f| f.key == key && f.flags & 1 != 0);
        let all = [data::MODEL, data::MODEL_HI, data::MODEL_LO].map(have);
        tracing::info!(loose = n, ?all, "model files");
        if all == [true; 3] { Ok(()) } else { Err("Skull vest: its model files aren't loaded. Run SkullVestSetup.exe, then restart the game") }
    }
}

/// A new log; the one before is kept beside it. Only ever added to: a copy that still has the old one open can't harm this.
fn log_to_file() {
    let (now, before) = (plugin_dir().join(format!("{NAME}.log")), plugin_dir().join(format!("{NAME}.previous.log")));
    let _ = std::fs::rename(&now, before);
    let file = std::fs::OpenOptions::new().create(true).append(true).open(now);
    if let Ok(file) = file {
        let _ = tracing_subscriber::fmt().with_ansi(false).with_target(false).with_writer(Mutex::new(file)).try_init();
    }
}

/// Only one copy of the plugin in this process registers.
fn first_copy() -> bool {
    // SAFETY: a plain query.
    let name: Vec<u16> = format!("Local\\{NAME}-{}", unsafe { GetCurrentProcessId() }).encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; the handle is kept until the copy is unloaded.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    // SAFETY: right after the call.
    let other = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if handle.is_null() {
        return false;
    }
    if other {
        // SAFETY: our handle.
        unsafe { CloseHandle(handle) };
        return false;
    }
    ONE.store(handle as isize, Ordering::Relaxed);
    true
}

/// A path for the log, which players post: without the name of their Windows user.
fn shown(path: &std::path::Path) -> String {
    let path = path.display().to_string();
    let parts: Vec<&str> = path.split('\\').collect();
    let user = parts.iter().position(|p| p.eq_ignore_ascii_case("users")).map(|n| n + 1);
    parts.iter().enumerate().map(|(n, p)| if Some(n) == user { "..." } else { p }).collect::<Vec<_>>().join("\\")
}

fn start(hook: &vh::Hook, module: HMODULE) {
    tracing::info!(version = env!("CARGO_PKG_VERSION"), hook = format_args!("{:#08x}", (hook.version)()), "Skull Vest: loaded");
    tracing::info!("game {}, plugin folder {}", shown(&std::env::current_exe().unwrap_or_default()), shown(&plugin_dir()));
    if let Some(register) = hook.unload_register {
        register(module, on_unload);
    }
    // As early as can be: the pictures of the interface are read from the start on.
    let _ = picture::watch((hook.game_base)() as usize);
    (hook.script_register)(module, script_main);
    REGISTERED.store(true, Ordering::Relaxed);
}

/// Loaded before ViceHook: starts once ViceHook is there, unless ViceHook has loaded a copy of its own by then.
unsafe extern "system" fn wait_for_hook(_: *mut core::ffi::c_void) -> u32 {
    // SAFETY: an address in our own module, which then stays loaded: nothing unloads it while this waits.
    unsafe {
        let mut us = std::ptr::null_mut();
        let from = GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
        if GetModuleHandleExW(from, wait_for_hook as *const () as *const u16, &mut us) == 0 {
            return 0;
        }
    }
    let _ = std::panic::catch_unwind(|| {
        let since = Instant::now();
        let mut told = false;
        loop {
            if let Some(hook) = vh::bind() {
                // Time for ViceHook to load the plugins beside it.
                if !told {
                    // SAFETY: a plain wait.
                    unsafe { Sleep(HOOK_LOADS_MS) };
                }
                if !first_copy() {
                    if told {
                        tracing::info!("ViceHook loaded a copy of its own: this one stays idle");
                    }
                    return;
                }
                if !told {
                    log_to_file();
                }
                tracing::info!(waited_s = since.elapsed().as_secs(), "loaded before ViceHook, which is there now");
                start(hook, MODULE.load(Ordering::Relaxed) as HMODULE);
                return;
            }
            if !told && since.elapsed() > Duration::from_secs(20) {
                told = true;
                log_to_file();
                tracing::warn!(
                    version = env!("CARGO_PKG_VERSION"),
                    "ViceHook.dll isn't loaded, so the vest can't work yet. Put SkullVest.asi in the same mods folder as ViceHook.dll. This one is in {}",
                    shown(&plugin_dir())
                );
            }
            // SAFETY: a plain wait.
            unsafe { Sleep(500) };
        }
    });
    0
}

/// How long ViceHook is given to load the plugins beside it.
const HOOK_LOADS_MS: u32 = 5000;

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _: *mut core::ffi::c_void) -> i32 {
    match reason {
        DLL_PROCESS_ATTACH => {
            MODULE.store(module as isize, Ordering::Relaxed);
            // SAFETY: our own module.
            unsafe { DisableThreadLibraryCalls(module) };
            match vh::bind() {
                Some(hook) => {
                    if first_copy() {
                        log_to_file();
                        start(hook, module);
                    }
                }
                // Loaded by a layer before ViceHook (a mods folder without ViceHook.dll in it): ViceHook doesn't load a
                // plugin twice, so this copy waits for it.
                // SAFETY: a plain call; the thread runs once Windows is done loading us.
                None => unsafe {
                    let thread = CreateThread(std::ptr::null(), 0, Some(wait_for_hook), std::ptr::null(), 0, std::ptr::null_mut());
                    if !thread.is_null() {
                        CloseHandle(thread);
                    }
                },
            }
        }
        DLL_PROCESS_DETACH => {
            if REGISTERED.swap(false, Ordering::Relaxed)
                && let Some(hook) = vh::get()
            {
                (hook.script_unregister)(module);
            }
            let one = ONE.swap(0, Ordering::Relaxed);
            if one != 0 {
                // SAFETY: our mutex.
                unsafe { CloseHandle(one as HANDLE) };
            }
        }
        _ => {}
    }
    1
}

/// Before a reload unloads us: the vest is the game's own again.
extern "C" fn on_unload() {
    if let Ok(f) = READY.try_lock()
        && let Some(f) = &*f
    {
        let _ = data::skin(f, None);
    }
    // None of these need the vest's data to have been found.
    if natives::base() != 0 {
        wheel::set(natives::base(), false);
        armour::keep(natives::base(), false);
        let was = picture::end(natives::base());
        tracing::info!(?was, "unloading");
    }
}

struct Notice {
    text: std::ffi::CString,
    until: Instant,
}

/// How long a notice stays.
const NOTICE: Duration = Duration::from_secs(12);

fn say(text: &str) -> Option<Notice> {
    tracing::info!("said: {text}");
    Some(Notice { text: std::ffi::CString::new(text).ok()?, until: Instant::now() + NOTICE })
}

fn draw(hook: &vh::Hook, n: &Notice) {
    let wide = 0.012 + n.text.as_bytes().len() as f32 * 0.0058;
    (hook.draw_rect)(0.02, 0.05, wide.min(0.9), 0.045, 0x0C0C_0EC8);
    (hook.draw_rect)(0.02, 0.05, 0.002, 0.045, 0xF2F2_F2FF);
    (hook.draw_text)(n.text.as_ptr(), 0.028, 0.058, 0.02, 0xF2F2_F2FF, 0);
}

/// You, once the world is up.
fn player() -> Option<Guid> {
    let loading: bool = native!(natives::GET_IS_LOADING_SCREEN_ACTIVE);
    let playing: bool = native!(natives::IS_PLAYER_PLAYING, 0i32);
    if loading || !playing {
        return None;
    }
    let ped: Guid = native!(natives::GET_PLAYER_PED, 0i32);
    let ped = ped.some()?;
    let there: bool = native!(natives::DOES_ENTITY_EXIST, ped);
    let dead: bool = native!(natives::IS_ENTITY_DEAD, ped, false);
    (there && !dead).then_some(ped)
}

enum Setup {
    /// Look for the game's data at this time.
    At(Instant),
    Looking(mpsc::Receiver<Result<data::Found, Vec<&'static str>>>, Instant),
    Done,
    /// Can't be used.
    Off,
}

struct Plugin {
    check: bool,
    setup: Setup,
    notice: Option<Notice>,
    /// Since when the world is up.
    up: Option<Instant>,
    refreshed: bool,
    /// When Jason's vests are looked at next; None: he has been given the vest, or can't be, since the world came up.
    vests: Option<Instant>,
    /// Whether the vest was given since the world came up: never twice, whatever became of it.
    given: bool,
    /// The skull vest is his: from then on it is looked after.
    owned: bool,
    /// How often in a row it was missing, and how often it was given back since the world came up.
    missing: u32,
    back: u32,
    /// Whether he wears it, and whether the game is kept from using it up.
    wears: bool,
    kept: Option<bool>,
    /// Whether its armour was used up since he last had more, and the armour last logged.
    spent: bool,
    left: f32,
    /// How often the game's clothing data, or what he owns, couldn't be found.
    tries: u32,
    unread: u32,
    /// Why what he owns couldn't be read last time.
    why: Option<wear::Unread>,
    /// When the game's data is looked at again.
    look: Instant,
    /// What the wheel's script was like last time.
    wheel: Option<wheel::State>,
    wheel_look: Instant,
    /// The skull vest's picture there, and how often the game read ours.
    picture: Option<(picture::State, [u32; 2], Option<(u64, u32)>)>,
    picture_look: Instant,
    /// The body armour he wore when it was last looked at, and when that is next.
    worn: Vec<u32>,
    worn_look: Instant,
}

/// How long the game gets to put a vest in his wardrobe.
const TAKES: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(10) };

/// What is to be done about the skull vest after a load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// It is on him.
    His,
    Give,
    InLockers,
    Nothing,
    /// Can't be told yet.
    Again,
}

/// `on_him`: the game's own answer; `owns`: all he has, if it could be read. Only what was read in full can say he has
/// none. One in a locker isn't in the wheel: he gets one on him, but never more than two in lockers, wherever the game
/// puts it.
fn next(on_him: Option<bool>, owns: Option<&wear::Owns>, given: bool) -> Next {
    if on_him == Some(true) || owns.is_some_and(|o| o.on_him(data::SKULL_VEST)) {
        return Next::His;
    }
    match owns.map(|o| o.count(data::SKULL_VEST)) {
        None => Next::Again,
        Some(2..) => Next::InLockers,
        Some(_) if given => Next::Nothing,
        Some(_) => Next::Give,
    }
}

impl Plugin {
    fn new(check: bool) -> Plugin {
        let now = Instant::now();
        Plugin { check, setup: Setup::At(now), notice: None, up: None, refreshed: false, vests: None, given: false, owned: false, missing: 0, back: 0, wears: false, kept: None, spent: false, left: -1.0, tries: 0, unread: 0, why: None, look: now, wheel: None, wheel_look: now, picture: None, picture_look: now, worn: Vec::new(), worn_look: now }
    }

    fn step(&mut self) {
        let now = Instant::now();
        let you = player();
        if you.is_none() {
            self.up = None;
            // Another save may be loaded next: what he owns there is looked at again.
            self.given = false;
            (self.owned, self.missing, self.back, self.unread, self.why) = (false, 0, 0, 0, None);
            self.look_after(false);
        } else if self.up.is_none() {
            self.up = Some(now);
            self.vests = Some(now + Duration::from_secs(6));
        }
        let up = self.up.is_some_and(|t| t.elapsed() > Duration::from_secs(3));
        self.set_up(up);
        // The wheel needs nothing of the vest's data.
        if up && now >= self.wheel_look {
            self.wheel_look = now + Duration::from_secs(5);
            // Again whenever the game has loaded its script anew.
            let wheel = wheel::set(natives::base(), true);
            if self.wheel.replace(wheel) != Some(wheel) {
                tracing::info!(?wheel, "the wheel's vest spot");
                if matches!(wheel, wheel::State::Strange | wheel::State::Own) {
                    self.notice = say("Skull vest: the item wheel can't be changed on this game version (see SkullVest.log)");
                }
            }
        }
        if up && now >= self.picture_look {
            self.picture_look = now + Duration::from_secs(5);
            // Only once the game's store was seen to be as we know it.
            let store = READY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(data::Found::pictures);
            let picture = (picture::set(natives::base(), store), picture::reads(), picture::watched());
            if self.picture.replace(picture) != Some(picture) {
                tracing::info!(state = ?picture.0, reads = ?picture.1, table_and_others = format_args!("{:X?}", picture.2), "the skull vest's picture");
            }
        }
        let (Some(ped), true, Setup::Done) = (you, up, &self.setup) else { return };
        // Never at zero while he wears it: that is when the game takes a vest away.
        if self.wears {
            if let Some(was) = armour::raise(ped, armour::SPENT)
                && !self.spent
            {
                self.spent = true;
                tracing::info!(was, now = armour::worn(ped), "the skull vest's armour is used up; it stays on");
            }
        }
        if now >= self.look {
            self.look = now + Duration::from_secs(5);
            let same = READY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|f| data::there(f) && data::skinned(f) == Some(data::SKULL_VEST));
            if !same {
                tracing::info!("the game loaded its clothing data anew");
                self.setup = Setup::At(now);
                self.refreshed = false;
                return;
            }
        }
        if now >= self.worn_look {
            self.worn_look = now + Duration::from_secs(2);
            if wear::is_jason(ped) {
                let worn = wear::worn_armour(ped);
                if worn != self.worn {
                    tracing::info!(left = armour::worn(ped), stored = armour::stored(ped), "he wears {worn:X?}");
                    self.worn = worn;
                }
                let left = armour::worn(ped);
                if (left - self.left).abs() >= 10.0 || (left <= armour::SPENT) != (self.left <= armour::SPENT) {
                    tracing::info!(left, "armour in the vest he wears");
                    self.left = left;
                }
                if left > armour::SPENT {
                    self.spent = false;
                }
                self.look_after(self.worn.contains(&data::SKULL_VEST));
                self.stay(ped);
            } else {
                self.look_after(false);
            }
        }
        // Loaded in with the vest already on: the game dressed him before it was the skull vest.
        if !self.refreshed && wear::is_jason(ped) {
            self.refreshed = true;
            tracing::info!(did = ?wear::refresh(ped, data::SKULL_VEST), "put on again after loading in");
        }
        if self.vests.is_some_and(|t| now >= t) {
            self.hand_out(ped);
        }
    }

    /// Gives Jason the skull vest if he has none.
    fn hand_out(&mut self, ped: Guid) {
        // Lucia, or not there yet: looked at again later.
        self.vests = Some(Instant::now() + Duration::from_secs(5));
        if !wear::is_jason(ped) {
            return;
        }
        let on_him = wear::has_on_him(ped, data::SKULL_VEST);
        let since = Instant::now();
        let owns = wear::own_vests(ped);
        let took_ms = since.elapsed().as_millis() as u64;
        match &owns {
            Ok(o) => tracing::info!(on_him, records = o.records, skipped = o.skipped, took_ms, "his vests (item, slot, worn): {:X?}", o.vests),
            Err(why) if self.why != Some(*why) => tracing::info!(on_him, took_ms, "what he owns can't be read: {why:?}"),
            Err(_) => {}
        }
        self.why = owns.as_ref().err().copied();
        let next = next(on_him, owns.as_ref().ok(), self.given);
        if next == Next::Again {
            self.unread += 1;
            if self.unread == 12 {
                self.notice = say(if matches!(self.why, Some(wear::Unread::TooMany(_))) {
                    "Skull vest: Jason owns more than the mod can look through (see SkullVest.log)"
                } else {
                    "Skull vest: what Jason owns can't be read (see SkullVest.log)"
                });
            }
            if self.unread >= 12 {
                self.vests = Some(Instant::now() + Duration::from_secs(60));
            }
            return;
        }
        self.vests = None;
        match next {
            // No armour at all by now: a save from 1.0.0, which gave the vest without any.
            Next::His => self.mine(ped, armour::NEW),
            Next::InLockers => self.notice = say("Skull vest: it's in a locker, not on Jason (see SkullVest.log)"),
            Next::Give => {
                self.given = true;
                self.give(ped, armour::NEW);
            }
            Next::Nothing | Next::Again => {}
        }
    }

    /// Gives him the skull vest, with `left` armour if he has none of his own.
    fn give(&mut self, ped: Guid, left: f32) {
        let had = wear::own_vests(ped).map_or(0, |o| o.count(data::SKULL_VEST));
        let did = wear::add_vest(ped, data::SKULL_VEST);
        // The game does it when it gets to it.
        let since = Instant::now();
        let mut on_him = false;
        while did.is_ok() && !on_him && since.elapsed() < TAKES {
            wear::wait(500);
            on_him = wear::has_on_him(ped, data::SKULL_VEST) == Some(true);
        }
        let took_ms = since.elapsed().as_millis() as u64;
        let owns = wear::own_vests(ped);
        tracing::info!(?did, refused = ?give::refused(), on_him, took_ms, "given; his vests now: {owns:X?}");
        let again = self.back > 0;
        on_him |= owns.as_ref().is_ok_and(|o| o.on_him(data::SKULL_VEST));
        if on_him {
            self.mine(ped, left);
        }
        self.notice = say(match &owns {
            _ if on_him && again => "The skull vest is back in the item wheel",
            _ if on_him => "Skull vest added: pick it in the item wheel's vest spot",
            Ok(o) if o.count(data::SKULL_VEST) > had => "Skull vest added, but the game put it in a locker",
            Err(_) if did.is_ok() => "Skull vest: can't tell whether the game took it (see SkullVest.log)",
            _ => "Skull vest: the game didn't take it (see SkullVest.log)",
        });
    }

    /// The skull vest is on him: the wheel shows it only if there is armour for it.
    fn mine(&mut self, ped: Guid, left: f32) {
        // Looked after only if the quick question works.
        self.owned = wear::has_on_him(ped, data::SKULL_VEST) == Some(true);
        self.missing = 0;
        tracing::info!(watched = self.owned, "the skull vest is his");
        self.fill(ped, left);
    }

    /// The wheel hides every vest while no armour is kept for one.
    fn fill(&self, ped: Guid, left: f32) {
        if wear::worn_armour(ped).is_empty() && armour::stored(ped) <= 0.0 {
            let did = armour::store(natives::base(), wear::JASON, left);
            tracing::info!(did, left, now = armour::stored(ped), "no armour was kept for a vest");
        }
    }

    /// Keeps the game from using up the vest while he wears the skull one.
    fn look_after(&mut self, wears: bool) {
        self.wears = wears;
        if wears || self.kept == Some(true) {
            let kept = armour::keep(natives::base(), wears);
            if kept != self.kept {
                tracing::info!(?kept, "the game is kept from using the vest up");
                self.kept = kept;
            }
        }
    }

    /// The skull vest stays his: given back if the game took it, and never without armour kept for it.
    fn stay(&mut self, ped: Guid) {
        if !self.owned {
            return;
        }
        match wear::has_on_him(ped, data::SKULL_VEST) {
            Some(true) => {
                self.missing = 0;
                if self.worn.is_empty() {
                    self.fill(ped, armour::SPENT);
                }
            }
            Some(false) => self.missing += 1,
            None => {}
        }
        if self.missing >= 3 {
            self.missing = 0;
            self.owned = false;
            if self.back < 5 {
                self.back += 1;
                tracing::info!(time = self.back, "the skull vest is gone");
                self.give(ped, armour::SPENT);
            }
        }
    }

    fn set_up(&mut self, up: bool) {
        match &self.setup {
            Setup::At(when) if up && when.elapsed() > Duration::ZERO => {
                if self.check
                    && let Err(why) = models()
                {
                    self.notice = say(why);
                    self.setup = Setup::Off;
                    return;
                }
                let (tell, told) = mpsc::channel();
                let everywhere = self.tries % 6 == 2;
                let started = std::thread::Builder::new().name("skull vest search".into()).spawn(move || {
                    let f = data::search(everywhere);
                    let missing = f.missing();
                    if !missing.is_empty() {
                        data::explain(&f);
                    }
                    let _ = tell.send(if missing.is_empty() { Ok(f) } else { Err(missing) });
                });
                self.setup = match started {
                    Ok(_) => Setup::Looking(told, Instant::now()),
                    Err(_) => Setup::At(Instant::now() + Duration::from_secs(20)),
                };
            }
            Setup::Looking(told, since) => match told.try_recv() {
                Ok(Ok(f)) => {
                    tracing::info!(took_ms = since.elapsed().as_millis() as u64, "found {f:X?}");
                    let did = data::prepare(&f).and_then(|()| data::skin(&f, Some(data::SKULL_VEST)));
                    match did {
                        Ok(()) => {
                            self.tries = 0;
                            tracing::info!(stock = f.pictures(), "the store of the item wheel's pictures");
                            *READY.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
                            self.setup = Setup::Done;
                        }
                        Err(e) => {
                            tracing::warn!("{e}");
                            self.notice = say("Skull vest: this game version isn't supported (see SkullVest.log)");
                            self.setup = Setup::Off;
                        }
                    }
                }
                Ok(Err(missing)) => {
                    tracing::info!("not all there yet: {missing:?}");
                    self.tries += 1;
                    if self.tries == 3 {
                        self.notice = say("Skull vest: still looking for the game's clothing data (see SkullVest.log)");
                    }
                    self.setup = Setup::At(Instant::now() + Duration::from_secs(20));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.setup = Setup::At(Instant::now() + Duration::from_secs(20)),
                Err(mpsc::TryRecvError::Empty) => {}
            },
            _ => {}
        }
    }
}

extern "C" fn script_main() {
    let Some(hook) = vh::get() else { return };
    let base = (hook.game_base)() as usize;
    // SAFETY: ViceHook's answer: the game's mapped image; [`metaped::there`] reads it safely first.
    let there = mods::metaped::there(base);
    let (wrong, hooked) = mods::metaped::others(base);
    // SAFETY: as above; only looked at when the routines are the known version's.
    let bad = if there { unsafe { natives::find(base) } } else { Vec::new() };
    let ready = there && bad.is_empty();
    tracing::info!(ready, "game checked");
    if !ready || !hooked.is_empty() {
        tracing::info!("not as in 1.0.2.1: {wrong:X?} {bad:?}; hooked by another mod: {hooked:X?}");
    }
    if !ready {
        let notice = say("Skull vest: this game version isn't supported, it is made for 1.0.2.1");
        while let Some(n) = notice.as_ref().filter(|n| n.until > Instant::now()) {
            draw(hook, n);
            (hook.wait)(0);
        }
        return;
    }
    let check = checks(&std::fs::read_to_string(plugin_dir().join(NAME).join(format!("{NAME}.ini"))).unwrap_or_default());
    let mut plugin = Plugin::new(check);
    loop {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            plugin.step();
            plugin.notice = plugin.notice.take().filter(|n| n.until > Instant::now());
            if let Some(n) = &plugin.notice {
                draw(hook, n);
            }
        }));
        (hook.wait)(0);
    }
}

#[cfg(test)]
mod hand_out_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_names_no_windows_user() {
        assert_eq!(shown(std::path::Path::new(r"C:\Users\Some One\VODKA\mods")), r"C:\Users\...\VODKA\mods");
        assert_eq!(shown(std::path::Path::new(r"D:\Games\mods")), r"D:\Games\mods");
    }

    #[test]
    fn he_gets_one_vest_and_never_a_second() {
        let owns = |vests: &[(u32, u32)]| wear::Owns { vests: vests.iter().map(|v| (v.0, v.1, false)).collect(), records: 9, skipped: 0 };
        let (none, black) = (owns(&[]), owns(&[(0x63EE_BFA8, wear::ARMOUR_ON_HIM)]));
        let locker = |n: usize| owns(&vec![(data::SKULL_VEST, 0x1D9B_C810); n]);
        let his = owns(&[(data::SKULL_VEST, wear::ARMOUR_ON_HIM)]);
        for o in [&none, &black, &locker(1)] {
            assert_eq!((next(Some(false), Some(o), false), next(Some(false), Some(o), true)), (Next::Give, Next::Nothing));
        }
        assert_eq!((next(Some(false), Some(&locker(2)), false), next(Some(false), Some(&locker(3)), true)), (Next::InLockers, Next::InLockers));
        // His by either answer, also when the rest can't be read (issue 2).
        assert_eq!((next(Some(true), None, false), next(None, Some(&his), false), next(Some(true), Some(&none), false)), (Next::His, Next::His, Next::His));
        // Never given while it can't be told what he has.
        assert_eq!((next(Some(false), None, false), next(None, None, false)), (Next::Again, Next::Again));
    }

    #[test]
    fn only_a_test_leaves_the_check_out() {
        assert!(checks("") && checks("key = F1\r\nvest = none\r\n; check = 0") && checks("check = 1"));
        assert!(!checks("vest = none\r\ncheck = 0\r\n") && !checks("check=0"));
        assert_eq!(size_of::<StreamFile>(), 280);
    }
}
