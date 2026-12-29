//! The fixes, the streaming budget and the arena's figure
//! (`title_hooks::{fixes, vram_budget}`) through the loader's own path, on
//! Windows: the title's functions run into each fault, made on purpose, and
//! come out of it. As `title_hooks.rs` does it for the speed hooks.
//!
//! ```text
//! VICTORY_TITLE_EXE=<the title's exe> cargo test -p victory-loader --test title_fixes
//! ```
//!
//! Without the variable the test does nothing.
#![cfg(windows)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use victory_loader::title_hooks::{
    self,
    fixes::{season, weather},
    vram_budget,
};
use victory_loader::{ImportResolver, Provenance, Resolution, UnimplementedPolicy, prepare};
use victory_pe::ImportSymbol;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};

extern "system" fn fill(at: *mut u8, byte: i32, len: usize) -> *mut u8 {
    // SAFETY: the C function's contract.
    unsafe { std::ptr::write_bytes(at, byte as u8, len) };
    at
}

extern "system" fn copy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    // SAFETY: the C function's contract.
    unsafe { std::ptr::copy_nonoverlapping(from, to, len) };
    to
}

/// The weather's schedule needs these two.
extern "system" fn cosine(x: f32) -> f32 {
    x.cos()
}

extern "system" fn sine(x: f32) -> f32 {
    x.sin()
}

/// Kernel functions from this PC and a few of the C library; anything else is a
/// stub that traps.
struct Host;

impl ImportResolver for Host {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        let ImportSymbol::Name { name, .. } = symbol else {
            return Resolution::Missing;
        };
        let own = match name.as_str() {
            "memset" => Some(fill as *const () as usize),
            "memcpy" => Some(copy as *const () as usize),
            "cosf" => Some(cosine as *const () as usize),
            "sinf" => Some(sine as *const () as usize),
            _ => None,
        };
        if let Some(address) = own {
            return Resolution::Found {
                address,
                provenance: Provenance::Host,
            };
        }
        if !dll.to_ascii_lowercase().starts_with("api-ms-win-core") {
            return Resolution::Missing;
        }
        let name = std::ffi::CString::new(name.as_str()).unwrap();
        // SAFETY: NUL-terminated names; kernel32 is always loaded.
        let found = unsafe {
            let kernel = LoadLibraryA(c"kernel32.dll".as_ptr().cast());
            GetProcAddress(kernel, name.as_ptr().cast())
        };
        found.map_or(Resolution::Missing, |f| Resolution::Found {
            address: f as *const () as usize,
            provenance: Provenance::Host,
        })
    }
}

/// The mapped image.
#[derive(Clone, Copy)]
struct Title(usize);

impl Title {
    fn set<T>(self, at: usize, v: T) {
        // SAFETY: the tests write only the title's own data, before anything
        // of the title runs that would use it.
        unsafe { ((self.0 + at) as *mut T).write_volatile(v) }
    }

    fn get<T: Copy>(self, at: usize) -> T {
        // SAFETY: inside the mapped image.
        unsafe { ((self.0 + at) as *const T).read_volatile() }
    }

    /// Where the `E8 rel32` at `at` goes.
    fn called(self, at: usize) -> usize {
        assert_eq!(self.get::<u8>(at), 0xE8);
        let d = unsafe { ((self.0 + at + 1) as *const i32).read_unaligned() };
        (self.0 + at + 5).wrapping_add_signed(d as isize)
    }
}

/// A free lock of the title's that is probed for as long as it takes: a wait
/// in the kernel needs the title's run-time library, which is not set up here.
const FREE: [u32; 8] = [0, u32::MAX, 0x7F, 0, 0, 0, 0, i32::MAX as u32];

#[test]
fn each_fault_is_survived() {
    let Some(path) = std::env::var_os("VICTORY_TITLE_EXE") else {
        println!("VICTORY_TITLE_EXE is not set: nothing to check");
        return;
    };
    // SAFETY: the only test of this process, before it makes a thread.
    unsafe {
        // The speed hooks are `title_hooks.rs`'s.
        std::env::set_var("VICTORY_TITLE_HOOKS", "0");
        std::env::set_var("VICTORY_TITLE_FIXES", "1");
        std::env::set_var("VICTORY_HOOK_VRAM_BUDGET", "1");
        std::env::set_var("VICTORY_LOG_BLOCK_ARENA", "1");
        // A benchmark goes without two of them.
        std::env::remove_var("VICTORY_BENCH");
    }
    let prepared = prepare(&std::fs::read(path).unwrap()).unwrap();
    let hash = prepared.original_hash.to_hex();
    let folder = tempfile::tempdir().unwrap();
    let image = victory_loader::load(&prepared, folder.path()).unwrap();
    image
        .bind_imports(&Host, UnimplementedPolicy::Trap)
        .unwrap();
    let (base, size) = (image.base(), image.info().size_of_image as usize);
    // SAFETY: mapped and bound just now; none of its code has run.
    unsafe { title_hooks::install_asked(base, size, &hash, |_| None) };
    assert_eq!(
        title_hooks::installed(),
        [
            "vram-budget",
            "block-arena",
            "mixer-lock",
            "comp-null",
            "frame-pool-init",
            "reflect-double-free",
            "range-lock",
            "element-pool",
            "highlight-masks",
            "weather",
            "rain",
            "rain-range",
            "season-sync"
        ]
    );
    let t = Title(base);
    let faults: [(&str, fn(Title)); 16] = [
        (
            "the mixer gives its lock back",
            the_mixer_gives_its_lock_back,
        ),
        ("a missing component is zero", a_missing_component_is_zero),
        ("a frame pool is waited for", a_frame_pool_is_waited_for),
        (
            "a full frame pool is tried again",
            a_full_frame_pool_is_tried_again,
        ),
        (
            "a full element pool answers none",
            a_full_element_pool_answers_none,
        ),
        (
            "a range is resized under the lock",
            a_range_is_resized_under_the_lock,
        ),
        (
            "a shared buffer is freed once",
            a_shared_buffer_is_freed_once,
        ),
        (
            "the streaming hears of a full card",
            the_streaming_hears_of_a_full_card,
        ),
        ("the arena is read", the_arena_is_read),
        (
            "the day before the first is the last",
            the_day_before_the_first_is_the_last,
        ),
        (
            "a clear ends a timed change's lock",
            a_clear_ends_a_timed_changes_lock,
        ),
        (
            "a hold ends by the shifted clock",
            a_hold_ends_by_the_shifted_clock,
        ),
        (
            "a lock left behind is given back",
            a_lock_left_behind_is_given_back,
        ),
        ("a season's rain falls", a_seasons_rain_falls),
        (
            "a height map keeps its frame's range",
            a_height_map_keeps_its_frames_range,
        ),
        ("the season follows the story", the_season_follows_the_story),
    ];
    for (what, check) in faults {
        println!("{what}");
        check(t);
    }
    // The arena's thread goes on looking at the image: it stays.
    std::mem::forget(image);
}

fn the_mixer_gives_its_lock_back(t: Title) {
    #[repr(C, align(64))]
    struct Mixer([u32; 0x400]);
    let mut m = Box::new(Mixer([0; 0x400]));
    m.0[..8].copy_from_slice(&FREE);
    // SAFETY: the title's function on a mixer with nothing to fill.
    unsafe {
        let mix: extern "system" fn(*mut Mixer, usize) = std::mem::transmute(t.0 + 0x526_7720);
        mix(&raw mut *m, 0);
    }
    assert_eq!(m.0[..2], FREE[..2], "still locked");
}

fn a_missing_component_is_zero(t: Title) {
    // A store with no component: its kind's count is 0.
    let kind = [0u64; 8];
    let store = [0, kind.as_ptr() as u64, 0, 0, kind.as_ptr() as u64, 0, 0, 0];
    // SAFETY: the title's function on that store.
    let got = unsafe {
        let value: extern "system" fn(*const u64, u32) -> u32 =
            std::mem::transmute(t.0 + 0x56_ED70);
        value(store.as_ptr(), 3)
    };
    assert_eq!(got, 0);
}

const POOL: usize = 2;
const CURSOR: usize = 0x77A_E340 + 8 * POOL;
const BASE: usize = 0x77A_E310 + 8 * POOL;
const FIRST: usize = 0x77A_E1D0 + 24 * POOL;
const AT: u64 = 0x1_0000_0000;

fn take(t: Title, size: usize, top: bool) -> u64 {
    // SAFETY: the title's function `(size, from the top, alignment's index,
    // count, pool)`.
    unsafe {
        let take: extern "system" fn(usize, u8, u32, usize, u32) -> u64 =
            std::mem::transmute(t.0 + 0x3_1E30);
        take(size, u8::from(top), 0, 1, POOL as u32)
    }
}

/// Runs `f`, which must not end before `then` has run.
fn waits_for(f: impl FnOnce() -> u64 + Send, then: impl FnOnce()) -> u64 {
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let waiting = s.spawn(|| {
            let v = f();
            done.store(true, SeqCst);
            v
        });
        std::thread::sleep(Duration::from_millis(60));
        assert!(!done.load(SeqCst), "did not wait");
        then();
        waiting.join().unwrap()
    })
}

fn a_frame_pool_is_waited_for(t: Title) {
    // The guard of a lock on the way counts as set up: the title's run-time
    // library, which would do that, is not.
    t.set(0x77A_E4C8, i32::MIN);
    for (top, want) in [(true, 0xFF00), (false, 0)] {
        t.set(CURSOR, 0u64);
        t.set(BASE, 0u64);
        t.set(FIRST, 0u64);
        let got = waits_for(
            || take(t, 0x100, top),
            || {
                // In the title's order, with a gap that it could have.
                t.set(CURSOR, 0x1_0000u64 << 32);
                std::thread::sleep(Duration::from_millis(5));
                t.set(FIRST, AT);
                t.set(BASE, AT);
            },
        );
        assert_eq!(got, AT + want, "from the top: {top}");
        let left = if top {
            0xFF00u64 << 32
        } else {
            0x1_0000 << 32 | 0x100
        };
        assert_eq!(t.get::<u64>(CURSOR), left);
    }
}

fn a_full_frame_pool_is_tried_again(t: Title) {
    for (top, want) in [(true, 0xFF00), (false, 0)] {
        t.set(CURSOR, 0x80u64 << 32 | 0x40);
        // The next frame: another base, an empty pool.
        let got = waits_for(
            || take(t, 0x100, top),
            || {
                t.set(BASE, AT);
                t.set(CURSOR, 0x1_0000u64 << 32);
            },
        );
        assert_eq!(got, AT + want, "from the top: {top}");
    }
}

fn a_full_element_pool_answers_none(t: Title) {
    // One known key, whose entry 0 is there.
    let (key, value, live) = ([77u64], [0u32, 0], [1u8; 8]);
    let entry = [key.as_ptr() as u64; 2];
    t.set(0x76D_5CD4, 1u32);
    t.set(0x76D_5CDC, 1u32);
    t.set(0x76D_5CE0, key.as_ptr() as usize);
    t.set(0x76D_5CF0, value.as_ptr() as usize);
    t.set(0x76D_5CC0, live.as_ptr() as usize);
    t.set(0x76D_5C98, entry.as_ptr() as usize);
    t.set(0x76D_5CA0, 8u32);
    // A pool whose free list is at its end.
    let mut pool = [0u64; 16];
    pool[4] = 0x7_0001_FFFE;
    t.set(0xA9E_C960, pool.as_ptr() as usize);
    let template = [0u8; 0x200];
    // SAFETY: the title's function on those.
    let got = unsafe {
        let make: extern "system" fn(u32, *const u8, *const u64, u8, u32) -> usize =
            std::mem::transmute(t.0 + 0xC3_2580);
        make(0, template.as_ptr(), key.as_ptr(), 0, 0)
    };
    assert_eq!((got, pool[4]), (0, 0x7_0001_FFFE));
}

fn a_range_is_resized_under_the_lock(t: Title) {
    const LOCK: usize = 0x76B_8E70;
    t.set(LOCK, FREE);
    let ranges = vec![0u64; 64];
    t.set(0x908_EFF0, ranges.as_ptr() as usize);
    t.set(0x908_F020, ranges.as_ptr() as usize);
    let object = vec![0u8; 0x200];
    let slots = [0u32, u32::MAX];
    let resize = t.called(0x82_CD41);
    let run = || {
        // SAFETY: what the title calls there, on an object without a range.
        unsafe {
            let resize: extern "system" fn(*const u8, u32, *const u32) -> u64 =
                std::mem::transmute(resize);
            resize(object.as_ptr(), 64, slots.as_ptr())
        }
    };
    assert_eq!(run(), 0);
    assert_eq!(t.get::<[u32; 2]>(LOCK), [0, u32::MAX], "still locked");
    // Somebody else has the lock: it waits for it from the start.
    // SAFETY: the title's own lock and unlock.
    let (take, give): (extern "system" fn(usize), extern "system" fn(usize)) = unsafe {
        (
            std::mem::transmute::<usize, extern "system" fn(usize)>(t.0 + 0x4B40),
            std::mem::transmute::<usize, extern "system" fn(usize)>(t.0 + 0x4D9_DAB0),
        )
    };
    take(t.0 + LOCK);
    assert_eq!(waits_for(run, || give(t.0 + LOCK)), 0);
    assert_eq!(t.get::<[u32; 2]>(LOCK), [0, u32::MAX], "still locked");
}

static FREED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

extern "system" fn free(p: usize) {
    if p != 0 {
        FREED.lock().unwrap().push(p);
    }
}

extern "system" fn nothing(_: usize, _: u32) {}

fn a_shared_buffer_is_freed_once(t: Title) {
    // The title's two ways to free are noted, not done.
    for at in [0x4FA_F600, 0x1B7_8860] {
        let mut old = 0;
        // SAFETY: 12 bytes at the start of a function that nothing runs.
        unsafe {
            let p = (t.0 + at) as *mut u8;
            let ok = VirtualProtect(p.cast(), 12, PAGE_EXECUTE_READWRITE, &mut old);
            assert_ne!(ok, 0);
            let mut code = vec![0x48, 0xB8]; // mov rax, free ; jmp rax
            code.extend((free as *const () as usize).to_le_bytes());
            code.extend([0xFF, 0xE0]);
            std::ptr::copy_nonoverlapping(code.as_ptr(), p, 12);
        }
    }
    // The object that the reset ends first.
    let table = [nothing as *const () as usize; 4];
    t.set(0x876_E9E8, table.as_ptr() as usize);
    // Buffers and views: the first and the third are shared, the second not.
    t.set(0x876_E640, [0x10usize, 0x21, 0x30]);
    t.set(0x876_E680, [0x10usize, 0x20, 0x30]);
    t.set(0x876_E660, [0x110usize, 0x121, 0x130]);
    t.set(0x876_E6A0, [0x110usize, 0x120, 0x130]);
    // SAFETY: what the title calls there.
    unsafe { std::mem::transmute::<usize, extern "system" fn()>(t.called(0x260_5A37))() };
    let mut freed = std::mem::take(&mut *FREED.lock().unwrap());
    freed.sort();
    let want = [0x10, 0x20, 0x21, 0x30, 0x110, 0x120, 0x121, 0x130];
    assert_eq!(freed, want);
    assert_eq!(t.get::<[usize; 3]>(0x876_E680), [0; 3]);
}

fn the_streaming_hears_of_a_full_card(t: Title) {
    const MB: u64 = 1 << 20;
    const LOADING: usize = 0xAB7_31E0;
    let ask = |at: usize| {
        // SAFETY: what the title calls there: `used() -> bytes`.
        unsafe { std::mem::transmute::<usize, extern "system" fn() -> u64>(t.called(at))() / MB }
    };
    let (evicts, loads, left) = (0x3E4_48A8, 0x1B_2BFC, 0x67_E4CE);
    let all = || [ask(evicts), ask(loads), ask(left)];
    // SAFETY: the title's "how much is left".
    let still_left: extern "system" fn() -> u64 = unsafe { std::mem::transmute(t.0 + 0x67_E4C0) };
    assert!(vram_budget::wanted());
    t.set(0x9C3_E060, 6_000 * MB);
    t.set(0x98D_26D8, 5_000 * MB);
    assert_eq!(all(), [5_000; 3]);
    // 800 MB of the heap beside it are free: the smaller of the two is left.
    // (The guard of "which console" counts as set up, as above.)
    t.set(0x71B_63B4, i32::MIN);
    t.set(0x98D_26E0 + 7 * 8, 800 * MB);
    assert_eq!(still_left(), 800 * MB);
    let full = vram_budget::Reading {
        demoted: 500 * MB,
        room: 0,
        capacity: 13_000 * MB,
    };
    for _ in 0..39 {
        vram_budget::reading(Some(full));
    }
    assert_eq!(all(), [5_000; 3], "left to QFV for ten seconds");
    for _ in 0..20 {
        vram_budget::reading(Some(full));
    }
    // 500 + 192 MB are missing: the pass that gives back is told so, the
    // others that nothing is left.
    assert_eq!(all(), [6_692, 6_000, 6_000]);
    // (As unsigned, -692 MB would be more than the 800.)
    assert_eq!(still_left(), 0);
    // The title waits for a load: its own figures.
    t.set(LOADING, 1u8);
    assert_eq!(all(), [5_000; 3]);
    t.set(LOADING, 0u8);
    assert_eq!(ask(evicts), 6_692);
    // The card holds as much as before: back to the title's own size in steps,
    // though there is little room.
    let empty = vram_budget::Reading {
        demoted: 0,
        room: 300 * MB,
        capacity: 15_000 * MB,
    };
    for _ in 0..19 {
        vram_budget::reading(Some(empty));
    }
    assert_eq!(ask(evicts), 6_692);
    for _ in 0..80 {
        vram_budget::reading(Some(empty));
    }
    assert_eq!(all(), [5_000; 3]);
    // The trap of a load over its budget is gone.
    assert_eq!(t.get::<u8>(0x227_9DAA), 0x90);
    println!("{}", report("vram-budget"));
}

fn report(name: &str) -> String {
    let hook = title_hooks::HOOKS.iter().find(|h| h.name == name).unwrap();
    hook.report.unwrap()()
}

fn the_arena_is_read(t: Title) {
    const MB: usize = 1 << 20;
    const ARENA: usize = 0x71C_2808;
    assert_eq!(report("block-arena"), "not made yet");
    // The title's own constructor `(object, bytes, memory, blocks, table)`.
    let blocks = 64u32;
    let mut table = vec![0u8; blocks as usize * 20 + 0x1000];
    // SAFETY: the title's function with room for its table. The memory it
    // hands out is never touched here.
    unsafe {
        let make: extern "system" fn(usize, usize, usize, u32, *mut u8) -> usize =
            std::mem::transmute(t.0 + 0x5B1_A7D0);
        make(
            t.0 + ARENA,
            2_199 * MB,
            0x10_0000,
            blocks,
            table.as_mut_ptr(),
        );
    }
    assert_eq!(
        report("block-arena"),
        "used_mb=0 size_mb=2199 peak_mb=0 never_used_mb=2199"
    );
    // Its allocator's own `alloc(blocks, bytes, alignment)` and `free(blocks,
    // offset)`: the counter follows, the peak stays.
    // SAFETY: as above; the lock that the title holds here is ours alone.
    unsafe {
        let alloc: extern "system" fn(usize, usize, usize) -> usize =
            std::mem::transmute(t.0 + 0x10C_A6D0);
        let free: extern "system" fn(usize, usize) = std::mem::transmute(t.0 + 0x53E_A050);
        let at = alloc(t.0 + ARENA + 0x38, 600 * MB, 0x1_0000);
        assert_ne!(at, u32::MAX as usize);
        assert_eq!(
            report("block-arena"),
            "used_mb=600 size_mb=2199 peak_mb=600 never_used_mb=1599"
        );
        free(t.0 + ARENA + 0x38, at);
    }
    assert_eq!(
        report("block-arena"),
        "used_mb=0 size_mb=2199 peak_mb=600 never_used_mb=1599"
    );
}

/// Weather data of our own in the title's places: five days with two types a
/// day, SUNNY until noon and WET until midnight, and types that no day has.
struct Weather {
    title: Title,
    presets: usize,
    patterns: usize,
}

const TYPES: usize = 20;
const HURRICANE: i32 = 11;
const LOCKED: i32 = 16;
const SUNNY: i32 = 17;
const WET: i32 = 18;
const DAYS: usize = 5;

/// The title's globals (see `title_hooks::fixes::{weather, weather_update}`).
const PREV: usize = 0xAB4_6190;
const TIMED: usize = 0xAB4_61B0;
const STAYS: usize = 0xAB4_61C5;
const HOLD: usize = 0xAB4_61C8;
const FORCED: usize = 0xAB4_61CC;
const FROZEN: usize = 0xAB4_61D0;
const BLEND: usize = 0xAB4_61E8;
const OVERRIDE: usize = 0xAB4_6418;
const CLOCK: usize = 0xAB5_CDC0;
const DAY_OFFSET: usize = 0xAB4_6140;
const TIME_OFFSET: usize = 0xAB4_6144;
const ON_MISSION: usize = 0x9E4_0E38;
const FALLING: usize = 0x9E6_FFD0;
const SCRIPT_LOCK: usize = 0xAAD_44E0;
const WEATHER_LOCK: usize = 0xAB4_5E60;
/// Not 0: the title's update has nothing to do.
const NO_UPDATE: usize = 0x751_B110;

impl Weather {
    fn new(t: Title) -> Weather {
        // The title's globals point there from now on: never freed.
        let memory = Box::leak(vec![0u64; 0x800].into_boxed_slice());
        let base = memory.as_mut_ptr() as usize;
        let put = |at: usize, v: u32| {
            // SAFETY: an aligned word of that memory.
            unsafe { ((base + at) as *mut u32).write(v) }
        };
        let point = |at: usize, to: usize| {
            put(at, (base + to) as u32);
            put(at + 4, ((base + to) >> 32) as u32);
        };
        // The kinds' names, then two presets: dry, and with rain.
        let (sunny, rain, hurricane) = (0x2000, 0x2004, 0x2008);
        put(sunny, 0x614A_1F91);
        put(rain, 0x54A6_9840);
        put(hurricane, 0x320D_0951);
        let (dry, rainy) = (0x2100, 0x2200);
        put(rainy + 0x18, 0.75f32.to_bits());
        for i in 0..TYPES {
            let at = i * 0x38;
            let base_with_rain = [7, 8, 10, 11, 12].contains(&i);
            put(at + 4, 0x100 + i as u32);
            point(at + 0x28, if base_with_rain { rainy } else { dry });
            point(
                at + 0x30,
                match i as i32 {
                    HURRICANE => hurricane,
                    WET => rain,
                    _ => sunny,
                },
            );
        }
        // A set of two halves of a season, each with the same days; a day is
        // the number of its pattern.
        let (set, halves, days, patterns) = (0x2400, 0x2500, 0x2600, 0x2800);
        point(set + 8, halves);
        put(set + 0x10, 2);
        for half in [halves, halves + 40] {
            point(half + 8, days);
            put(half + 0x10, DAYS as u32);
        }
        let (types, until) = (0x2700, 0x2710);
        put(types, SUNNY as u32);
        put(types + 4, WET as u32);
        put(until, 0.5f32.to_bits());
        put(until + 4, 1.0f32.to_bits());
        for day in 0..DAYS {
            put(days + 4 * day, day as u32);
            let at = patterns + 80 * day;
            for (list, to) in [(0x10, types), (0x20, types), (0x30, until)] {
                point(at + list, to);
                put(at + list + 8, 2);
            }
        }
        t.set(0xAB4_5E80, TYPES as u32);
        t.set(0xAB4_5EB8, base);
        t.set(0xAB4_6538, base + set);
        t.set(0xAB4_6540, 1u16);
        t.set(0xAB4_6528, base + patterns);
        t.set(0xAB4_6530, DAYS as u16);
        t.set(0xAB4_6548, [0u32, 0]);
        // Half of a type's time is the way to it.
        t.set(0xAB4_651C, 0.5f32);
        t.set(0x856_E340, 0usize);
        t.set(ON_MISSION, 0u8);
        t.set(OVERRIDE, -1i32);
        t.set(SCRIPT_LOCK, FREE);
        t.set(WEATHER_LOCK, FREE);
        let w = Weather {
            title: t,
            presets: base + dry,
            patterns: base + patterns,
        };
        w.quiet();
        w
    }

    /// Nothing forced, nothing under way; 10 June 2026, 12:10.
    fn quiet(&self) {
        let t = self.title;
        t.set(PREV, [SUNNY, -1]);
        t.set(PREV + 8, 0f32);
        t.set(TIMED, -1i32);
        t.set(HOLD, 0i32);
        t.set(FORCED, -1i32);
        t.set(FROZEN, 0u8);
        t.set(BLEND, [-1i32; 2]);
        t.set(CLOCK, [3i32, 10, 5, 2026, 12, 10, 0, 0]);
        t.set(DAY_OFFSET, 0i32);
        t.set(TIME_OFFSET, 0f32);
        t.set(FALLING, -1f32);
        t.set(NO_UPDATE, 1u32);
    }

    /// The title's update, with ours around it.
    fn update(&self) {
        // SAFETY: the title's function, which finds nothing to do.
        unsafe { self.title.function::<extern "system" fn()>(0x237_0F50)() }
    }

    fn locks(&self) -> [[u32; 2]; 2] {
        [SCRIPT_LOCK, WEATHER_LOCK].map(|at| self.title.get(at))
    }
}

impl Title {
    /// The title's function at `at`.
    ///
    /// # Safety
    /// `F` is that function's type.
    unsafe fn function<F: Copy>(self, at: usize) -> F {
        let at = self.0 + at;
        assert_eq!(size_of::<F>(), size_of::<usize>());
        // SAFETY: the caller's promise; a function pointer is an address.
        unsafe { std::mem::transmute_copy(&at) }
    }
}

fn the_day_before_the_first_is_the_last(t: Title) {
    let w = Weather::new(t);
    for day in 0..DAYS {
        // SAFETY: the title's `day_before([set, half, day]) -> pattern`.
        let before: extern "system" fn(*const [u32; 3]) -> usize =
            unsafe { t.function(0x237_0F00) };
        let got = before(&[0, 1, day as u32]);
        assert_eq!(got, w.patterns + 80 * ((day + DAYS - 1) % DAYS), "{day}");
    }
}

fn a_clear_ends_a_timed_changes_lock(t: Title) {
    let w = Weather::new(t);
    // SAFETY: what a script's "clear" runs.
    let clear: extern "system" fn() = unsafe { t.function(0x3EB_8510) };
    // A change that would force its type at its end.
    t.set(TIMED, WET);
    t.set(STAYS, 1u8);
    clear();
    assert_eq!((t.get::<u8>(STAYS), t.get::<i32>(TIMED)), (0, WET));
    // A forced type goes back to the schedule, as before.
    w.quiet();
    t.set(FORCED, WET);
    clear();
    assert_eq!(t.get::<i32>(FORCED), -1);
}

fn a_hold_ends_by_the_shifted_clock(t: Title) {
    let w = Weather::new(t);
    // SAFETY: the title's functions of a date.
    let (add_days, seconds): (
        extern "system" fn(*mut [i32; 8], i32) -> u64,
        extern "system" fn(*const [i32; 8], u32) -> i32,
    ) = unsafe { (t.function(0x51A_D0A0), t.function(0x535_1DC0)) };
    // The type is forced at the end of its change, and the schedule asked for.
    let release = || {
        t.set(TIMED, LOCKED);
        t.set(TIMED + 4, [1f32, 0.0]);
        t.set(STAYS, [1u8, 1]);
        t.set(0xAB4_61C0, 45f32);
        // The clock's speed: a minute in five seconds.
        t.set(0xAB4_9E78, 1f32);
        t.set(0x7F0_28E4, 5_000i32);
        t.set(0xABB_EF4C, 0.1f32);
        // SAFETY: the title's `forced(this is the frame's last) -> ended`.
        let forced: extern "system" fn(u8) -> u8 = unsafe { t.function(0x237_1B40) };
        assert_eq!(forced(1), 1);
        assert_eq!(t.get::<i32>(FORCED), LOCKED);
        // On the way to the schedule's type.
        assert_eq!(t.get::<i32>(TIMED), WET);
    };
    for days in [-3, 0, 4] {
        w.quiet();
        t.set(DAY_OFFSET, days);
        // 12:10 and 2:24 are 14:34. The type lasts from noon to midnight, so
        // the way to it ends at 18:00.
        t.set(TIME_OFFSET, 0.1f32);
        release();
        let mut end: [i32; 8] = t.get(CLOCK);
        end[4..].copy_from_slice(&[18, 0, 0, 0]);
        add_days(&mut end, days);
        let late = t.get::<i32>(HOLD) - seconds(&end, 1970);
        assert!(late.abs() <= 2, "{days} days: {late} s late");
        // Its end is ahead: it stays, and ends once it is past, though the
        // type is still forced.
        w.update();
        assert_ne!(t.get::<i32>(HOLD), 0);
        t.set(CLOCK + 16, 15i32); // 17:34 in all
        w.update();
        assert_ne!(t.get::<i32>(HOLD), 0);
        t.set(CLOCK + 16, 16i32);
        w.update();
        assert_eq!(t.get::<i32>(HOLD), 0, "{days} days");
    }
    println!("{}", report("weather"));
}

fn a_lock_left_behind_is_given_back(t: Title) {
    let w = Weather::new(t);
    let free = [[0, u32::MAX]; 2];
    let state = || {
        (
            t.get::<i32>(FORCED),
            t.get::<u8>(FROZEN),
            t.get::<i32>(TIMED),
        )
    };
    // A type of the schedule's goes at once, a freeze with it.
    t.set(FORCED, WET);
    t.set(FROZEN, 1u8);
    assert_eq!(weather::let_go_now(), Some(true));
    assert_eq!((state(), w.locks()), ((-1, 0, -1), free));
    // A freeze alone.
    t.set(FROZEN, 1u8);
    assert_eq!(weather::let_go_now(), Some(true));
    assert_eq!((state(), w.locks()), ((-1, 0, -1), free));
    // A type that no day has: over time to one that a day has.
    w.quiet();
    t.set(FORCED, LOCKED);
    assert_eq!(weather::let_go_now(), Some(true));
    let (forced, _, timed) = state();
    assert!(forced == LOCKED && [SUNNY, WET].contains(&timed));
    assert_eq!(w.locks(), free);
    // The story's: a hurricane; anything in a mission; a change under way.
    w.quiet();
    let stays = |what| {
        let before = state();
        assert_eq!(weather::let_go_now(), Some(false), "{what}");
        assert_eq!((state(), w.locks()), (before, free), "{what}");
    };
    t.set(FORCED, HURRICANE);
    stays("a hurricane");
    t.set(FORCED, WET);
    t.set(ON_MISSION, 1u8);
    stays("in a mission");
    t.set(ON_MISSION, 0u8);
    let presets = Box::leak(Box::new([0u32, 1]));
    t.set(0x856_E340, &raw const *presets as usize);
    stays("in a cutscene");
    t.set(0x856_E340, 0usize);
    t.set(TIMED, SUNNY);
    stays("a timed change");
    t.set(TIMED, -1i32);
    // Somebody has one of the locks: not now, without a wait.
    // SAFETY: the title's own lock and unlock.
    let (take, give): (extern "system" fn(usize), extern "system" fn(usize)) =
        unsafe { (t.function(0x4B40), t.function(0x4D9_DAB0)) };
    for lock in [SCRIPT_LOCK, WEATHER_LOCK] {
        take(t.0 + lock);
        let other = std::thread::spawn(weather::let_go_now);
        assert_eq!(other.join().unwrap(), None);
        assert_eq!(state(), (WET, 0, -1));
        // This thread has it already: once more, and it still has it.
        let count = |lock| t.get::<u32>(lock + 0x10);
        assert_eq!(count(lock), 1);
        assert_eq!(weather::let_go_now(), Some(true));
        assert_eq!(count(lock), 1);
        give(t.0 + lock);
        assert_eq!(w.locks(), free);
        w.quiet();
        t.set(FORCED, WET);
    }
}

fn a_seasons_rain_falls(t: Title) {
    let w = Weather::new(t);
    let types: usize = t.get(0xAB4_5EB8);
    let record = types + WET as usize * 0x38;
    let now = || {
        // SAFETY: a type's record of ours: its preset and its atmosphere.
        let (preset, atmosphere) = unsafe {
            (
                ((record + 0x28) as *const usize).read_volatile(),
                ((record + 4) as *const u32).read_volatile(),
            )
        };
        (t.get::<f32>(FALLING), preset - w.presets, atmosphere)
    };
    let (dry, wet) = ((-1.0, 0, 0x112), (0.75, 0x100, 0x108));
    w.update();
    assert_eq!(now(), dry);
    // By the schedule; forced, as by a benchmark's hold; in a mission, not.
    t.set(PREV, [WET, -1]);
    w.update();
    assert_eq!(now(), wet);
    t.set(PREV, [SUNNY, -1]);
    w.update();
    assert_eq!(now(), dry);
    t.set(FORCED, WET);
    w.update();
    assert_eq!(now(), wet);
    println!("{}", report("rain"));
    t.set(ON_MISSION, 1u8);
    w.update();
    assert_eq!(now(), dry);
}

fn a_height_map_keeps_its_frames_range(t: Title) {
    // Both calls of the pass get the phase until there is a copy.
    let phase = vec![0u64; 0x400];
    let phase = phase.leak().as_mut_ptr() as usize;
    t.set(0x852_7BC0, phase);
    let range = |v: [f32; 2]| {
        // SAFETY: the phase of ours.
        unsafe { ((phase + 0xF50) as *mut [f32; 2]).write_volatile(v) }
    };
    let read = || {
        [(0x359_DEFD, 0xF50), (0x359_DF10, 0xF54)].map(|(at, field)| {
            // SAFETY: what the title calls there, and the read behind it.
            unsafe {
                let phase: extern "system" fn() -> usize = std::mem::transmute(t.called(at));
                (phase().wrapping_add(field) as *const f32).read_volatile()
            }
        })
    };
    range([300.0, -20.0]);
    assert_eq!(read(), [300.0, -20.0]);
    // The way to the renderer. (It reads the size of a table first.)
    let table = vec![0u64; 16].leak().as_ptr() as usize;
    let object = [table; 8];
    t.set(0x8FD_C520, object.as_ptr() as usize);
    // SAFETY: the title's `prepare(phase)`.
    let prepare: extern "system" fn(usize) -> u64 = unsafe { t.function(0x200_E050) };
    prepare(phase);
    range([310.0, -10.0]);
    assert_eq!(read(), [300.0, -20.0]);
    println!("{}", report("rain-range"));
}

/// The seasons in the title's places, by the names that it has for them, and
/// the title's own list of the story, save and load.
fn the_season_follows_the_story(t: Title) {
    const WINTER: [u32; 3] = [0x3EAC_282A, 0xB0DC_B669, 0xD74C_17E3];
    const SPRING: [u32; 3] = [0x6A4F_DBC9, 0x011C_FBC6, 0x6F9D_6D8A];
    const SUMMER: [u32; 3] = [0x91F6_D955, 0xE402_EEEA, 0x968B_63D3];
    const AUTUMN: [u32; 3] = [0x6C51_F409, 0xB0F3_4E0C, 0x2F8A_57A0];
    const SEASON: usize = 0xAB4_6548;
    const SLOTS: usize = 8;
    let w = Weather::new(t);
    // Four seasons with two halves each.
    let sets = vec![0u64; 3 * 4].leak().as_mut_ptr() as usize;
    let halves = vec![0u64; 5 * 8].leak().as_mut_ptr() as usize;
    for (i, [season, early, late]) in [WINTER, SPRING, SUMMER, AUTUMN].into_iter().enumerate() {
        // SAFETY: the memory of the two lists above.
        unsafe {
            let set = sets + 24 * i;
            (set as *mut u32).write(season);
            ((set + 8) as *mut usize).write(halves + 80 * i);
            ((set + 16) as *mut u16).write(2);
            for (j, name) in [early, late].into_iter().enumerate() {
                let half = halves + 80 * i + 40 * j;
                (half as *mut [u32; 2]).write([name, 100 + (i * 2 + j) as u32]);
            }
        }
    }
    t.set(0xAB4_6538, sets);
    t.set(0xAB4_6540, 4u16);
    // The list, as the title probes it: by the low bits, then the next.
    let list = vec![0u32; 3 * SLOTS].leak().as_mut_ptr() as usize;
    let story = |facts: &[u32]| {
        // SAFETY: the memory of the list above.
        let list = unsafe { std::slice::from_raw_parts_mut(list as *mut [u32; 3], SLOTS) };
        list.fill([0; 3]);
        for fact in facts {
            let mut at = *fact as usize % SLOTS;
            while list[at][0] != 0 {
                at = (at + 1) % SLOTS;
            }
            list[at] = [*fact, 0xFFFF, 0];
        }
        t.set(0x9DF_7A2C, facts.len() as u32);
    };
    t.set(0x9DF_7A30, list);
    t.set(0x9DF_7A28, SLOTS as u32);
    let chapters = [
        (0x0161_2DBB, [WINTER[0], WINTER[2]], [0u32, 1]),
        (0x63F7_F2EB, [SPRING[0], SPRING[1]], [1, 0]),
        (0x35C1_167E, [SPRING[0], SPRING[2]], [1, 1]),
        (0x47B0_3A5C, [SUMMER[0], SUMMER[1]], [2, 0]),
        (0x9817_5B29, [AUTUMN[0], AUTUMN[1]], [3, 0]),
    ];
    let facts: Vec<u32> = chapters.iter().map(|c| c.0).collect();
    let free = [[0, u32::MAX]; 2];
    let sync = || season::sync_now().expect("no lock is busy");
    // The start, before the first chapter.
    story(&[]);
    t.set(SEASON, [0u32, 0]);
    let start = (WINTER[0], WINTER[1]);
    assert_eq!(sync(), (0, start, start));
    let mut before = start;
    for (i, (_, [season, half], place)) in chapters.into_iter().enumerate() {
        // All chapters up to this one are in the list.
        story(&facts[..=i]);
        t.set(DAY_OFFSET, 3i32);
        assert_eq!(sync(), (i + 1, before, (season, half)));
        assert_eq!(t.get::<[u32; 2]>(SEASON), place);
        // The title's own part of it: the schedule's offset goes.
        assert_eq!(t.get::<i32>(DAY_OFFSET), 0);
        assert_eq!(w.locks(), free);
        before = (season, half);
        // Not again, and not back.
        assert_eq!(sync(), (i + 1, before, before));
        story(&facts[..i]);
        assert_eq!(sync(), (i, before, before));
    }
    // From the start to the last at once. Not in a mission; not a season that
    // no chapter has.
    story(&facts);
    t.set(SEASON, [0u32, 0]);
    t.set(0x98F_84A8, 1u8);
    assert_eq!(sync(), (5, start, start));
    t.set(0x98F_84A8, 0u8);
    t.set(SEASON, [2u32, 1]);
    let late_summer = (SUMMER[0], SUMMER[2]);
    assert_eq!(sync(), (5, late_summer, late_summer));
    t.set(SEASON, [0u32, 0]);
    assert_eq!(sync().2, (AUTUMN[0], AUTUMN[1]));

    // What the title puts into a save is the two names, and it takes them back.
    let save = [0u32; 16].map(std::cell::Cell::new);
    // SAFETY: the title's save and load of the clock and the season.
    let (keep, load): (
        extern "system" fn(*const std::cell::Cell<u32>),
        extern "system" fn(*const std::cell::Cell<u32>) -> u64,
    ) = unsafe { (t.function(0x288_0CB0), t.function(0x288_0D50)) };
    // The save notes the session's number too.
    const SESSION: usize = 0x9E2_4D98;
    let mut session = [0u64; 0x40];
    session[0x178 / 8] = 1;
    t.set(SESSION, session.as_ptr() as usize);
    keep(save.as_ptr());
    t.set(SESSION, 0usize);
    assert_eq!([save[10].get(), save[11].get()], [AUTUMN[0], AUTUMN[1]]);
    t.set(SEASON, [0u32, 0]);
    load(save.as_ptr());
    assert_eq!(t.get::<[u32; 2]>(SEASON), [3, 0]);
    // A save of the first chapter after play in the last. The title clears the
    // list before a load: believed. If it did not, the save keeps its season.
    save[10].set(WINTER[0]);
    save[11].set(WINTER[1]);
    let winter_after = |clear: bool| {
        story(&facts);
        season::played();
        if clear {
            // SAFETY: the title's own clear, with nothing registered.
            unsafe { t.function::<extern "system" fn()>(0x3B2_6250)() };
            assert_eq!(t.get::<u32>(0x9DF_7A2C), 0, "the list is not empty");
            story(&facts[..1]);
        }
        load(save.as_ptr());
        sync()
    };
    assert_eq!(winter_after(false), (5, start, start));
    assert_eq!(winter_after(true), (1, start, (WINTER[0], WINTER[2])));
}
