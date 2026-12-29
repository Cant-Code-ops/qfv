//! The title's fixed-size memory that the output and scene sizes decide: the
//! arena its back buffers (and on Series S its interface plane) are carved from, the
//! render target heap and the alias pool.
//!
//! What the title does (game_scarlett_master.exe 1.0.2.1, image offsets):
//!
//! - **Output arena.** +0x247ad10 takes one block, 82 MB on Series S and 64 MB
//!   on Series X (the two constants at +0x247ad45), and carves every copy of
//!   the back buffer from it: RGBA8 in tiles of 128x128, 64 KiB each. On
//!   Series S +0x5eb2590 first takes the interface plane's copies there. A
//!   target that does not fit stops at the `int3` at +0x56a2afd, and 2 MB or
//!   more left over at the one at +0x247af2d. The sizes are the title's own
//!   two cases, two copies at 4K and two at 1080p with a 4K plane, rounded up
//!   to 2 MB; here the same sum is made for this run's output, plane and
//!   copies (three with triple buffering, `victory_gpu::limiter`). This is the
//!   only code that writes these constants.
//! - **Render target heap.** The third of the sizes at +0x6186250 (Series S)
//!   and +0x61862a0 (Series X): 1277 and 2199 MB. Full, it stops at +0x2219650.
//!   The first number of each row, a total, is read by nothing (+0x1e1ced0
//!   copies the nine after it), so it stays. The allocator over it (at
//!   [`HEAP`], made by +0x5b1a7d0) keeps the size of a block in 32 bits
//!   (+0x554f6d3): a heap of 4 GB or more loses its upper part.
//! - **Alias pool.** 64 KiB pages, 0x1290 on Series S and 0x2c60 on Series X
//!   (+0x1d488ac), their addresses in a table of 0x2c60 at +0x75eaee0. Too few
//!   stop at +0x2473e88.
//!
//! Series X's own sizes hold a scene of 2560x1440. For a larger one
//! (`ultrawide::larger_scene`, `VICTORY_LARGE_RENDER_POOLS`, on) both grow to
//! [`scene_heap`] and [`SCENE_PAGES`]; at any other they are not touched. The
//! heap is committed whole at the start, on the card, so its growth is card
//! memory; the pool's pages cost nothing until a target is put in them.
//!
//! Sources: the arena sum is `backbuffer_budget_for` of tequila
//! (<https://github.com/recompdev/tequila>, GPL-3.0-or-later, commit
//! `207a096`, `apps/larp/src/hooks.rs`); the heap and pool sizes, and moving
//! the pool's table, are VI-Ultrawide's (MIT, commit `9f5c60f`, notice in
//! `ultrawide/ui.rs`). That a full-size 4K scene needs these two, and no other
//! of the title's budgets, is from tequila's `enlarge_render_pools` (same
//! commit) and Darner's `apps/darner/src/heap_budget.rs` (GPL-3.0-or-later,
//! commit `70ad47f92`; its 8000 MB is 3904 MB to the allocator).

use crate::resolution::{Patched, Site};

const MIB: u64 = 1 << 20;
const FOUR_K: (u32, u32) = (3840, 2160);

/// What a run needs memory for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub out: (u32, u32),
    /// The interface's layout size (on Series S its plane's).
    pub ui: (u32, u32),
    /// The scene's size, before upscaling.
    pub scene: (u32, u32),
    pub series_s: bool,
    /// Copies of each target the title keeps: 2, or 3 with triple buffering.
    pub copies: u32,
    /// Enlarged pools for the hardened PS5 Pro graphics preset.
    pub heavy_graphics: bool,
}

/// The bytes a target of `w`x`h` takes in the arena.
pub fn surface((w, h): (u32, u32)) -> u64 {
    u64::from(w.div_ceil(128)) * u64::from(h.div_ceil(128)) * 0x1_0000
}

/// The arena for `n`: its targets, rounded up to 2 MB.
pub fn arena_bytes(n: &Need) -> u64 {
    let plane = if n.series_s { surface(n.ui) } else { 0 };
    (u64::from(n.copies) * (surface(n.out) + plane)).next_multiple_of(2 * MIB)
}

/// The arena's two constants: `mov eax, <Series S>; mov ecx, <Series X>`.
pub const ARENA: Site = Site {
    at: 0x247ad45,
    what: "output arena size",
    bytes: &[0xb8, 0x00, 0x00, 0x20, 0x05, 0xb9, 0x00, 0x00, 0x00, 0x04],
};
const STOCK_ARENA: [u64; 2] = [0x520_0000, 0x400_0000];

/// The arena this run gets: what `n` takes, never below the console's own.
fn arena_given(n: &Need) -> u64 {
    arena_bytes(n).max(STOCK_ARENA[usize::from(!n.series_s)])
}

/// What goes at [`ARENA`]: this console's constant, the other's as it was.
fn arena_code(n: &Need) -> Option<Vec<u8>> {
    let mut sizes = STOCK_ARENA;
    sizes[usize::from(!n.series_s)] = arena_given(n);
    let mut c = vec![0xb8];
    c.extend(u32::try_from(sizes[0]).ok()?.to_le_bytes());
    c.push(0xb9);
    c.extend(u32::try_from(sizes[1]).ok()?.to_le_bytes());
    Some(c)
}

/// +0x247ad10, after the back buffers are made: `int3` unless less than 2 MB
/// of the arena is left over.
pub const LEFT_OVER: Site = Site {
    at: 0x247af25,
    what: "output arena's left-over check",
    bytes: &[0x48, 0x3d, 0xff, 0xff, 0x1f, 0x00, 0x76, 0x01, 0xcc], // cmp rax, 1FFFFFh ; jbe +1 ; int3
};

/// What goes at [`LEFT_OVER`]: `jmp +1` in place of `jbe +1`.
fn left_over_code() -> Vec<u8> {
    let mut c = LEFT_OVER.bytes[..8].to_vec();
    c[6] = 0xeb;
    c
}

/// Sizes the output arena for `n`. `Err`: it is left as it was, and the title
/// must not be made to keep more copies than two.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and no thread runs its
/// code yet.
#[cfg(windows)]
pub unsafe fn size_arena(base: usize, size: usize, n: &Need) -> Result<(), String> {
    let said = |site: &Site, done: Patched| match done {
        Patched::Done => Ok(()),
        other => Err(format!("{} at title+{:#x}: {other:?}", site.what, site.at)),
    };
    let code = arena_code(n).ok_or("an output arena past 4 GB")?;
    // Both are looked at before either is written.
    for site in [&ARENA, &LEFT_OVER] {
        // SAFETY: the caller's promise.
        said(site, unsafe {
            crate::resolution::matches(base, size, site)
        })?;
    }
    // SAFETY: as above.
    said(&ARENA, unsafe {
        crate::resolution::write(base, size, &ARENA, &code)
    })?;
    // SAFETY: as above.
    said(&LEFT_OVER, unsafe {
        crate::resolution::write(base, size, &LEFT_OVER, &left_over_code())
    })?;
    tracing::info!(
        mb = arena_given(n) / MIB,
        copies = n.copies,
        w = n.out.0,
        h = n.out.1,
        "output arena sized"
    );
    println!(
        "output arena   {} MB for {} copies of {}x{}{}",
        arena_given(n) / MIB,
        n.copies,
        n.out.0,
        n.out.1,
        if n.series_s {
            format!(" and of the {}x{} interface plane", n.ui.0, n.ui.1)
        } else {
            String::new()
        }
    );
    Ok(())
}

/// The render target heap's size on each console: its place and stock value.
const HEAPS: [(usize, u64); 2] = [(0x6186268, 1277 * MIB), (0x61862b8, 2199 * MIB)];
/// The title keeps a heap's size in 32 bits.
const HEAP_MAX: u64 = 0xfff0_0000;
/// Pages of the alias pool on each console, and what the title's table holds.
const PAGES: [u32; 2] = [0x1290, TABLE_PAGES];
const TABLE_PAGES: u32 = 0x2c60;
/// The most pages asked for: 8 GB.
const PAGES_MAX: u64 = 0x2_0000;

/// The alias pool's pages for a scene above 2560x1440. It had 1293 MB in use
/// with a 3840x2160 scene (669 of its 710 at 2560x1440).
const SCENE_PAGES: u32 = 0xffff;
/// The render target heap for a 3840x2160 scene. Measured on the house save
/// (Series X, 4K output): 2068 MB in use of the stock 2199 with a 2560x1440
/// scene (2018 once the title's start had made its targets), and 2748 with
/// 3840x2160. The room left over is 2.5 times the stock's, as the scene is
/// 2.25 times as large.
const HEAP_4K: u64 = 3200 * MIB;

/// The render target heap floor for the hardened PS5 Pro graphics preset.
const HEAVY_HEAP: u64 = 3840 * MIB;
/// The alias/transient pool page floor for the hardened PS5 Pro graphics
/// preset (896 MiB in 64 KiB pages).
const HEAVY_PAGES: u32 = 0x3800;

/// The render target heap for `scene`: from the stock size at 2560x1440 to
/// [`HEAP_4K`] at 3840x2160, by the tiles a target of that size takes.
fn scene_heap(scene: (u32, u32)) -> u64 {
    let (stock, four_k) = (surface(crate::ultrawide::SCENE_MAX), surface(FOUR_K));
    let more = surface(scene).saturating_sub(stock);
    HEAPS[1].1
        + ((HEAP_4K - HEAPS[1].1) * more)
            .div_ceil(four_k - stock)
            .next_multiple_of(MIB)
}

/// The allocator of the render target heap: in it, its size (+0x60) and the
/// bytes in use (+0x58), as the title's own "bytes free" (+0x78aff0) reads them.
#[cfg_attr(not(windows), allow(dead_code))]
const HEAP: usize = 0x71c2808;

/// Pixels to size the pools by, as a 4K output's, when a 4K output's do not
/// do: the output's, or an interface's that is far larger than 4K.
fn pool_pixels(n: &Need) -> Option<u64> {
    let px = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    (px(n.out) > px(FOUR_K) || px(n.ui) > 6450 * 2700).then(|| px(n.out).max(px(n.ui)))
}

/// The heap and page count `n` needs, `None` for what the console has.
fn pools(n: &Need) -> (Option<u64>, Option<u32>) {
    let own = usize::from(!n.series_s);
    let (stock_heap, stock_pages) = (HEAPS[own].1, PAGES[own]);
    let four_k = u64::from(FOUR_K.0) * u64::from(FOUR_K.1);
    let (heap, pages) = match pool_pixels(n) {
        Some(px) => (
            (HEAPS[1].1 * px).div_ceil(four_k).next_multiple_of(MIB),
            (u64::from(TABLE_PAGES) * px)
                .div_ceil(four_k)
                .min(PAGES_MAX) as u32,
        ),
        // Series S past the 1080p it is laid out for: what Series X has.
        None if n.series_s && (n.out.0 > 1920 || n.out.1 > 1080 || n.ui != FOUR_K) => {
            (HEAPS[1].1, TABLE_PAGES)
        }
        None => (stock_heap, stock_pages),
    };
    let (heap, pages) = if crate::ultrawide::larger_scene(n.scene) {
        (heap.max(scene_heap(n.scene)), pages.max(SCENE_PAGES))
    } else {
        (heap, pages)
    };
    let (heap, pages) = if n.heavy_graphics {
        (heap.max(HEAVY_HEAP), pages.max(HEAVY_PAGES))
    } else {
        (heap, pages)
    };
    (
        (heap > stock_heap).then_some(heap),
        (pages > stock_pages).then_some(pages),
    )
}

/// The block that picks the page count and reserves the pool: `mov eax,
/// <Series S>; mov esi, <Series X>; cmovne rsi, rax; mov ecx, esi; shl ecx,
/// 16; call +0x5eb2780`.
const PAGE_COUNT: Site = Site {
    at: 0x1d488ac,
    what: "alias pool page count",
    bytes: &[
        0xb8, 0x90, 0x12, 0x00, 0x00, 0xbe, 0x60, 0x2c, 0x00, 0x00, 0x48, 0x0f, 0x45, 0xf0, 0x89,
        0xf1, 0xc1, 0xe1, 0x10, 0xe8, 0xbc, 0x9e, 0x16, 0x04,
    ],
};
const RESERVE: usize = 0x5eb2780;
const PAGE_TABLE: usize = 0x75eaee0;
/// The instructions that name the table (`lea r11` or `lea r8`): the image
/// offset of each one's operand, which ends it.
const PAGE_TABLE_USES: [usize; 4] = [0x2473fa4, 0x247407c, 0x24740ef, 0x5eb2790];
/// The heap is only used for some targets when title memory cannot be had:
/// these two jumps make that every target, for a heap at [`HEAP_MAX`].
const DIRECT: [(usize, [u8; 2], [u8; 2]); 2] = [
    (0x193e1e3, [0x75, 0x14], [0xeb, 0x14]),
    (0x193e202, [0x74, 0x2c], [0x90, 0x90]),
];

fn rel(to: i64, next: usize) -> Option<[u8; 4]> {
    Some(i32::try_from(to - next as i64).ok()?.to_le_bytes())
}

/// What goes at [`PAGE_COUNT`]: `mov esi, pages; mov rcx, rsi; shl rcx, 16;
/// call`, for either console.
fn page_count_code(pages: u32) -> Vec<u8> {
    let mut c = vec![0x90; 7];
    c.push(0xbe);
    c.extend(pages.to_le_bytes());
    c.extend([0x48, 0x89, 0xf1, 0x48, 0xc1, 0xe1, 0x10, 0xe8]);
    let next = PAGE_COUNT.at + c.len() + 4;
    c.extend(rel(RESERVE as i64, next).expect("both in the image"));
    c
}

/// One place to write: its offset, the bytes there, the bytes to be there.
type Edit = (usize, Vec<u8>, Vec<u8>);

/// Every place to write for the pools of `n`. `table`: the image offset of our
/// own page table, for more pages than the title's holds; `None` if that is
/// needed and missing or out of reach.
fn pool_edits(n: &Need, table: Option<i64>) -> Option<Vec<Edit>> {
    let (heap, pages) = pools(n);
    let mut e = Vec::new();
    if let Some(want) = heap {
        let (at, stock) = HEAPS[usize::from(!n.series_s)];
        e.push((
            at,
            stock.to_le_bytes().to_vec(),
            want.min(HEAP_MAX).to_le_bytes().to_vec(),
        ));
        if want >= HEAP_MAX {
            e.extend(DIRECT.map(|(at, old, new)| (at, old.to_vec(), new.to_vec())));
        }
    }
    let Some(pages) = pages else {
        return Some(e);
    };
    if pages > TABLE_PAGES {
        let moved = |t: i64, at: usize| {
            let old = rel(PAGE_TABLE as i64, at + 4)?;
            Some((at, old.to_vec(), rel(t, at + 4)?.to_vec()))
        };
        let t = table?;
        for at in PAGE_TABLE_USES {
            e.push(moved(t, at)?);
        }
    }
    e.push((
        PAGE_COUNT.at,
        PAGE_COUNT.bytes.to_vec(),
        page_count_code(pages),
    ));
    Some(e)
}

/// The first place of `edits` that does not hold the title's own bytes.
fn not_stock(image: &[u8], edits: &[Edit]) -> Option<usize> {
    edits
        .iter()
        .find(|(at, old, _)| image.get(*at..at + old.len()) != Some(&old[..]))
        .map(|e| e.0)
}

/// Whether [`grow_pools`] will find the title's own bytes everywhere it writes
/// for `n`. Nothing is written.
///
/// # Safety
/// The image of `size` bytes at `base` is mapped.
pub unsafe fn can_grow(base: usize, size: usize, n: &Need) -> bool {
    // SAFETY: the caller's promise; read only here.
    let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
    // (Any table within reach: only what is there now matters.)
    pool_edits(n, Some(size as i64)).is_some_and(|e| not_stock(image, &e).is_none())
}

/// Grows the render target heap and the alias pool for `n` (nothing where the
/// console's own do), all places or none; said either way. Whether the pools
/// are what `n` needs.
///
/// # Safety
/// As [`size_arena`].
#[cfg(windows)]
pub unsafe fn grow_pools(base: usize, size: usize, n: &Need) -> bool {
    let (heap, pages) = pools(n);
    if heap.is_none() && pages.is_none() {
        return true;
    }
    // Zeroed, writable, for the life of the process like the title's own.
    let table = pages
        .filter(|&p| p > TABLE_PAGES)
        .and_then(|p| near(base, size, p as usize * 8))
        .map(|t| t as i64 - base as i64);
    let Some(edits) = pool_edits(n, table) else {
        tracing::warn!(
            "output memory: the title's pools are not grown, no memory within reach of its image for the page table"
        );
        println!("output memory  pools not grown, no memory within reach of the title's image");
        return false;
    };
    // SAFETY: the caller's promise; read only here.
    let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
    if let Some(at) = not_stock(image, &edits) {
        tracing::warn!(
            site = format_args!("{at:#x}"),
            "output memory: the title's pools are not grown, its bytes there are not the ones expected (another build?)"
        );
        println!("output memory  pools not grown, title+{at:#x} is not stock");
        return false;
    }
    for (i, (at, _, new)) in edits.iter().enumerate() {
        // SAFETY: inside the image and stock (checked above), nothing runs
        // it yet.
        if let Patched::Failed(why) = unsafe { crate::resolution::poke(base + at, new) } {
            tracing::warn!(
                site = format_args!("{at:#x}"),
                why,
                "output memory: the title's pools are not grown, not patched"
            );
            println!("output memory  pools not grown, title+{at:#x}: {why}");
            for (at, old, _) in &edits[..i] {
                // SAFETY: as above; the bytes that were there.
                let _ = unsafe { crate::resolution::poke(base + at, old) };
            }
            return false;
        }
    }
    let heap_mb = heap.map_or(0, |h| h.min(HEAP_MAX) / MIB);
    let pool_mb = pages.map_or(0, |p| u64::from(p) * 0x1_0000 / MIB);
    tracing::info!(heap_mb, pool_mb, "output memory: pools grown (0: stock)");
    println!("output memory  render target heap {heap_mb} MB, alias pool {pool_mb} MB (0: stock)");
    true
}

/// How full the render target heap is: its size and the bytes in use, `None`
/// before the title made it.
///
/// # Safety
/// The title's image is mapped at `base`, and it is the build this module
/// knows.
#[cfg(windows)]
pub unsafe fn heap_use(base: usize) -> Option<(u64, u64)> {
    // SAFETY: aligned words of the image's writable data, the caller's promise.
    let word = |at: usize| unsafe { ((base + HEAP + at) as *const u64).read_volatile() };
    let size = word(0x60);
    (size != 0).then(|| (size, word(0x58)))
}

/// The page numbers of the alias pool: how many, and where they are, `None`
/// before the title made it.
///
/// # Safety
/// As [`heap_use`].
#[cfg(windows)]
pub unsafe fn alias_pages(base: usize) -> Option<(usize, *const usize)> {
    const COUNT: usize = 0x75eaeb8;
    let operand = base + PAGE_TABLE_USES[0];
    // SAFETY: as above; the operand of a `lea` in its code.
    let (count, disp) = unsafe {
        (
            ((base + COUNT) as *const u64).read_volatile(),
            (operand as *const i32).read_unaligned(),
        )
    };
    let table = (operand + 4).wrapping_add_signed(disp as isize);
    (1..=PAGES_MAX)
        .contains(&count)
        .then_some((count as usize, table as *const usize))
}

/// The report's line: the size and the most used so far of the render target
/// heap and of the alias pool, in MB.
pub fn say_used((heap_mb, heap_peak_mb): (u64, u64), (alias_mb, alias_peak_mb): (usize, usize)) {
    tracing::info!(
        heap_mb,
        heap_peak_mb,
        alias_mb,
        alias_peak_mb,
        "output memory: the title's render pools, most used so far"
    );
}

/// Fresh zeroed read-write memory of `len` bytes that every instruction of
/// the image can reach with a 32-bit displacement: the nearest free place
/// above it, then below (Windows may load it so high that nothing is above).
/// Never freed.
#[cfg(windows)]
pub(crate) fn near(base: usize, size: usize, len: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc,
    };
    near_places(base, size, len).find_map(|at| {
        // SAFETY: fresh memory of our own, or nothing.
        let p = unsafe {
            VirtualAlloc(
                at as *const _,
                len,
                MEM_RESERVE | MEM_COMMIT,
                PAGE_READWRITE,
            )
        };
        (!p.is_null()).then_some(p as usize)
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
fn near_places(base: usize, size: usize, len: usize) -> impl Iterator<Item = usize> {
    const GRANULE: usize = 0x1_0000;
    const TRIES: usize = 0x4000; // 1 GB each way
    let above = (base + size).next_multiple_of(GRANULE);
    let below = base - base % GRANULE;
    let room = len.next_multiple_of(GRANULE);
    (0..TRIES)
        .map(move |i| above + i * GRANULE)
        .chain((0..TRIES).map_while(move |i| {
            below
                .checked_sub(room + i * GRANULE)
                .filter(|&a| a >= GRANULE)
        }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ultrawide::ui_size;

    const STOCK_SCENE: (u32, u32) = (2560, 1440);

    fn need(out: (u32, u32), series_s: bool, copies: u32) -> Need {
        Need {
            out,
            ui: ui_size(out),
            scene: STOCK_SCENE,
            series_s,
            copies,
            heavy_graphics: false,
        }
    }

    /// The title's file as it is mapped, from `VICTORY_TITLE_EXE`; `None`
    /// (said) without it.
    pub(crate) fn title_image() -> Option<Vec<u8>> {
        let Some(path) = std::env::var_os("VICTORY_TITLE_EXE") else {
            println!("VICTORY_TITLE_EXE is not set: nothing to check");
            return None;
        };
        let file = std::fs::read(path).expect("VICTORY_TITLE_EXE");
        let u16_at = |at: usize| u16::from_le_bytes(file[at..at + 2].try_into().unwrap()) as usize;
        let u32_at = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let mut image = vec![0; u32_at(pe + 0x50)];
        let sections = pe + 24 + u16_at(pe + 20);
        for i in 0..u16_at(pe + 6) {
            let s = sections + 40 * i;
            let (va, len, raw) = (u32_at(s + 12), u32_at(s + 16), u32_at(s + 20));
            let len = len.min(image.len().saturating_sub(va));
            image[va..va + len].copy_from_slice(&file[raw..raw + len]);
        }
        Some(image)
    }

    #[test]
    fn the_stock_sizes_come_out_of_the_sum() {
        // Series X: two 4K buffers. Series S: two of 1080p, two of the plane.
        assert_eq!(arena_bytes(&need((3840, 2160), false, 2)), STOCK_ARENA[1]);
        assert_eq!(arena_bytes(&need((1920, 1080), true, 2)), STOCK_ARENA[0]);
        for n in [need((3840, 2160), false, 2), need((1920, 1080), true, 2)] {
            assert_eq!(arena_code(&n).unwrap(), ARENA.bytes);
        }
        // Three 4K buffers on Series X, as `limiter` had it.
        assert_eq!(arena_bytes(&need((3840, 2160), false, 3)), 0x600_0000);
        // As tequila's own table has them.
        for (out, bytes) in [
            ((2560, 1440), 0x5e0_0000),
            ((1280, 720), 0x480_0000),
            ((5120, 2160), 0xb20_0000),
            ((3440, 1440), 0x800_0000),
            ((5120, 1440), 0xbc0_0000),
            ((2560, 1080), 0x6c0_0000),
            ((2560, 1600), 0x680_0000),
        ] {
            assert_eq!(arena_bytes(&need(out, true, 2)), bytes, "{out:?}");
        }
    }

    /// Every target fits, less than 2 MB is left over, and the constant for
    /// the other console stays as it was.
    #[test]
    fn every_copy_fits_the_arena() {
        for out in [
            (1280, 720),
            (2560, 1080),
            (2560, 1440),
            (3440, 1440),
            (3840, 1600),
            (5120, 1440),
            (5120, 2160),
            (5440, 1440),
            (7680, 4320),
        ] {
            for (series_s, copies) in [(false, 2), (false, 3), (true, 2), (true, 3)] {
                let n = need(out, series_s, copies);
                let plane = if series_s { surface(n.ui) } else { 0 };
                let used = u64::from(copies) * (surface(out) + plane);
                let left = arena_bytes(&n) - used;
                assert!(left < 2 * MIB, "{n:?}: {left:#x} left");
                let c = arena_code(&n).unwrap();
                assert_eq!((c.len(), c[0], c[5]), (ARENA.bytes.len(), 0xb8, 0xb9));
                let s = u32::from_le_bytes(c[1..5].try_into().unwrap());
                let x = u32::from_le_bytes(c[6..10].try_into().unwrap());
                let sizes = [u64::from(s), u64::from(x)];
                let own = usize::from(!series_s);
                assert_eq!(sizes[own], arena_bytes(&n).max(STOCK_ARENA[own]));
                assert_eq!(sizes[1 - own], STOCK_ARENA[1 - own]);
            }
        }
    }

    #[test]
    fn pools_grow_only_where_the_consoles_own_do_not_do() {
        // Series S at what it is laid out for, Series X up to 4K.
        assert_eq!(pools(&need((1920, 1080), true, 2)), (None, None));
        assert_eq!(pools(&need((1280, 720), true, 2)), (None, None));
        for out in [(1920, 1080), (3440, 1440), (5120, 1440), (3840, 2160)] {
            assert_eq!(pools(&need(out, false, 2)), (None, None), "{out:?}");
        }
        // Series S above it: Series X's, inside the title's own table.
        for out in [(2560, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            let n = need(out, true, 2);
            assert_eq!(pools(&n), (Some(2199 * MIB), Some(0x2c60)), "{out:?}");
            assert_eq!(pool_edits(&n, None).unwrap().len(), 2);
        }
        // Past 4K both grow, with a table of our own.
        let n = need((5120, 2160), false, 2);
        let (heap, pages) = pools(&n);
        assert!(heap.unwrap() > 2199 * MIB && heap.unwrap() < HEAP_MAX);
        assert!(pages.unwrap() > TABLE_PAGES);
        assert_eq!(pool_edits(&n, Some(0xb100000)).unwrap().len(), 6);
        // No table to be had, or one out of reach: nothing is written.
        assert_eq!(pool_edits(&n, None), None);
        assert_eq!(pool_edits(&n, Some(1 << 32)), None);
        // 8K: past what 32 bits hold, so targets go to title memory first.
        let n = need((7680, 4320), false, 2);
        assert!(pools(&n).0.unwrap() >= HEAP_MAX);
        assert_eq!(pool_edits(&n, Some(0xb100000)).unwrap().len(), 8);
    }

    /// Series X at 4K: no byte changes up to a 2560x1440 scene; above it the
    /// heap, the table's four uses and the page count do.
    #[test]
    fn pools_grow_for_a_scene_above_1440p_only() {
        let at = |scene| Need {
            scene,
            ..need(FOUR_K, false, 3)
        };
        for scene in [(1920, 1080), (2227, 1252), (2560, 1440), (2572, 1447)] {
            assert_eq!(pools(&at(scene)), (None, None), "{scene:?}");
            assert_eq!(pool_edits(&at(scene), None), Some(vec![]));
        }
        for (scene, mb) in [
            ((2880, 1620), 2418),
            ((3440, 1440), 2511),
            ((5120, 1440), 3089),
            (FOUR_K, 3200),
        ] {
            let n = at(scene);
            assert_eq!(pools(&n), (Some(mb * MIB), Some(SCENE_PAGES)), "{scene:?}");
            let e = pool_edits(&n, Some(0xb100000)).unwrap();
            let places: Vec<usize> = e.iter().map(|e| e.0).collect();
            assert_eq!(
                places,
                [
                    0x61862b8, 0x2473fa4, 0x247407c, 0x24740ef, 0x5eb2790, 0x1d488ac
                ]
            );
            assert_eq!(e[0].2, (mb * MIB).to_le_bytes());
            assert_eq!(pool_edits(&n, None), None);
        }
        // Wider than 2560 but no larger: the title's own heap is enough.
        assert_eq!(pools(&at((3440, 1000))), (None, Some(SCENE_PAGES)));
    }

    #[test]
    fn heavy_graphics_floors_pools_independent_of_scene_size() {
        let n = Need {
            heavy_graphics: true,
            ..need(FOUR_K, false, 3)
        };
        assert_eq!(pools(&n), (Some(HEAVY_HEAP), Some(HEAVY_PAGES)));
        assert_eq!(HEAVY_HEAP, 3840 * MIB);
        assert_eq!(HEAVY_PAGES, 0x3800);
        const {
            assert!(HEAVY_HEAP < HEAP_MAX);
            assert!(HEAVY_PAGES > TABLE_PAGES);
        }
        let edits = pool_edits(&n, Some(0xb10_0000)).unwrap();
        assert_eq!(edits.len(), 6);
        assert_eq!(edits[0].2, HEAVY_HEAP.to_le_bytes());
        // A larger scene keeps the higher of the two floors.
        let n_4k_scene = Need {
            scene: FOUR_K,
            heavy_graphics: true,
            ..need(FOUR_K, false, 3)
        };
        assert_eq!(pools(&n_4k_scene), (Some(HEAVY_HEAP), Some(SCENE_PAGES)));
    }

    /// One byte off anywhere: nothing is grown.
    #[test]
    fn another_build_is_refused() {
        let Some(mut image) = title_image() else {
            return;
        };
        let n = Need {
            scene: FOUR_K,
            ..need(FOUR_K, false, 2)
        };
        let can = |i: &[u8]| {
            // SAFETY: the slice's own bytes.
            unsafe { can_grow(i.as_ptr() as usize, i.len(), &n) }
        };
        assert!(can(&image));
        for (place, ..) in pool_edits(&n, Some(0xb100000)).unwrap() {
            image[place] ^= 1;
            assert!(!can(&image), "{place:#x}");
            image[place] ^= 1;
        }
    }

    #[test]
    fn the_left_over_check_is_jumped_over() {
        assert_eq!(
            left_over_code(),
            [0x48, 0x3d, 0xff, 0xff, 0x1f, 0x00, 0xeb, 0x01]
        );
    }

    #[test]
    fn the_page_count_code_fills_its_place() {
        let c = page_count_code(0x2c60);
        assert_eq!(c.len(), PAGE_COUNT.bytes.len());
        // The same call at the same end.
        assert_eq!(c[19..], PAGE_COUNT.bytes[19..]);
    }

    #[test]
    fn our_memory_is_within_reach_of_the_whole_image() {
        let (base, size) = (0x1_4000_0000usize, 0xb06_d000);
        let mut n = 0;
        for at in near_places(base, size, 0x3000) {
            assert_eq!(at % 0x1_0000, 0);
            assert!(at >= base + size || at + 0x3000 <= base);
            assert!(at.abs_diff(base) + size + 0x3000 < i32::MAX as usize);
            n += 1;
        }
        assert_eq!(n, 0x8000);
    }

    #[test]
    fn every_place_is_stock_in_the_titles_file() {
        let Some(image) = title_image() else {
            return;
        };
        for site in [&ARENA, &LEFT_OVER, &PAGE_COUNT] {
            let there = &image[site.at..site.at + site.bytes.len()];
            assert_eq!(there, site.bytes, "{}", site.what);
        }
        for out in [(3440, 1440), (5120, 2160), (7680, 4320)] {
            for series_s in [false, true] {
                for scene in [STOCK_SCENE, FOUR_K] {
                    let n = Need {
                        scene,
                        ..need(out, series_s, 2)
                    };
                    for (at, old, new) in pool_edits(&n, Some(0xb100000)).unwrap() {
                        assert_eq!(image[at..at + old.len()], old, "{at:#x}");
                        assert_eq!(old.len(), new.len(), "{at:#x}");
                    }
                }
            }
        }
    }
}
