//! The highlight masks of a Series S that upscales with the title's own
//! upscaler.
//!
//! The title draws what it highlights (the focus view's objects, a throw's
//! arc, a scanned vehicle, a shop's weapon) into two masks at the scene's
//! size, and its composite, at the output's size, reads two masks of that
//! size. On a Series S the title's render scale is smaller than its post-
//! process size (for example 1280x720 to 1920x1080), so `is_upscaling()`
//! returns true and the own upscaler loads `TAA2U:CS_TAA2_Resolve`.
//!
//! `TAA2U:CS_TAA2_Resolve` is already dispatched at full output resolution
//! and computes both temporally resolved highlight masks there, writing them
//! to UAVs `u17` and `u19`. However, `bind_mask_resources` (`0x127_5C30`)
//! checks `is_upscaling()` and, when true, binds `u17` and `u19` to the
//! smaller scene-size scratch UAVs instead of the output-size UAVs
//! `[scene + 0x78]` and `[scene + 0x90]`. `TAA2U` then wrote output-sized
//! coordinates into the smaller scratch textures and left the real output
//! masks unwritten, so the composite showed whatever else lived in their
//! memory. (Running FidelityFX's `MASKS` pass afterwards still raced on
//! those scratch UAVs without a UAV barrier and bilinearly stretched the
//! smaller mask to output size.)
//!
//! On a Series S when `is_upscaling()` is true:
//! 1. During the own upscaler's bind (`0x28F_356B`), `is_upscaling()` inside
//!    `bind_mask_resources` is reported as false so `u17`/`u19` bind directly
//!    to `[scene + 0x78]` and `[scene + 0x90]`. `TAA2U:CS_TAA2_Resolve` writes
//!    both highlight masks directly at full output resolution while leaving
//!    the scene-size scratch UAVs untouched.
//! 2. At the own upscaler's history call (`0x28F_3B30`), when masks are active
//!    (`scene[0x3e] == 0 && scene[0x60] == 1`), we bind the untouched
//!    scene-size scratch UAVs, run `CS_TAA2_EntityMask` at scene size (no WAW
//!    race), and run the title's own `HISTORY` pass (`CS_TAA2_CopyEntityMask`)
//!    so the scene-size history stays accurate for the next frame.
//! 3. Finally, we call `HISTORY_HELPER` with `is_upscaling()` reported as
//!    false so the title emits its own UAV-to-SRV (`0x103`) transitions on
//!    `[scene + 0x70]` and `[scene + 0x88]`, matching the native post-resolve
//!    resource state before the composite samples them.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "highlight-masks",
    switch: "VICTORY_FIX_HIGHLIGHT_MASKS",
    class: Class::Fix,
    what: "a Series S's highlight masks are filled at full output size under the title's own upscaler",
    plan,
    live: None,
    report: Some(report),
};

/// Where the own upscaler's render binds mask resources before `TAA2U:CS_TAA2_Resolve`:
/// `call 0x127_5C30` with `rcx = &scene_copy`.
const BIND_CALL: usize = 0x28F_356B;
const BIND_CALL_CODE: [u8; 5] = [0xE8, 0xC0, 0x26, 0x98, 0xFE];
/// `bind_mask_resources(rcx scene)`: binds input SRVs, history SRVs, and output UAVs.
const BIND_FN: usize = 0x127_5C30;
const BIND_FN_CODE: [u8; 11] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30,
];
/// Inside `bind_mask_resources`: `call is_upscaling` deciding between scratch UAVs
/// and `[scene + 0x78]` / `[scene + 0x90]`.
const BIND_UPSCALE_CALL: usize = 0x127_62B8;
const BIND_UPSCALE_CALL_CODE: [u8; 5] = [0xE8, 0x63, 0x43, 0x4E, 0x04];
/// Whether render size differs from post-process size: `() -> al`.
const IS_UPSCALING: usize = 0x575_A620;
const IS_UPSCALING_CODE: [u8; 12] = [
    0x8B, 0x05, 0xD2, 0x46, 0x2A, 0x04, 0x8B, 0x0D, 0x30, 0x1F, 0x88, 0x03,
];
/// Where the own upscaler's render keeps the masks' history: `call 0x28F_1360`.
const HISTORY_CALL: usize = 0x28F_3B30;
const HISTORY_CALL_CODE: [u8; 5] = [0xE8, 0x2B, 0xD8, 0xFF, 0xFF];
/// `keep_mask_history(rcx scene)`: checks `scene[0x3e] == 0 && scene[0x60] == 1`,
/// calls [`HISTORY_HELPER`], then dispatches `CS_TAA2_CopyEntityMask`.
const HISTORY: usize = 0x28F_1360;
const HISTORY_CODE: [u8; 8] = [0x48, 0x83, 0xEC, 0x28, 0x80, 0x79, 0x3E, 0x00];
/// Transitions and binds source masks as SRVs (`0x103`) and history masks as UAVs (`0x105`).
const HISTORY_HELPER: usize = 0x28F_13A0;
const HISTORY_HELPER_CODE: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38];
/// Inside [`HISTORY_HELPER`]: `call is_upscaling` choosing scratch vs `[scene + 0x70/88]`.
const HISTORY_UPSCALE_CALL: usize = 0x28F_13E0;
const HISTORY_UPSCALE_CALL_CODE: [u8; 5] = [0xE8, 0x3B, 0x92, 0xE6, 0x02];
/// Dispatches one of the TAA2 mask compute shaders: `(ecx kind, edx w, r8d h)`.
/// `kind = 3` is `CS_TAA2_EntityMask`.
const MASK_DISPATCH: usize = 0x28F_1790;
const MASK_DISPATCH_CODE: [u8; 10] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xD3];
/// Whether the console is a Series S: `() -> al`.
const IS_SERIES_S: usize = 0x7_5140;
const IS_SERIES_S_CODE: [u8; 10] = [0x48, 0x83, 0xEC, 0x28, 0x8B, 0x0D, 0xE2, 0x39, 0xD9, 0x06];

/// Render-size width and height populated by `0x575_A260` on upscaler init.
const RENDER_W: usize = 0x7B9_93B4;
const RENDER_H: usize = 0x7B9_93B8;
/// Scene-size history mask targets dereferenced by [`HISTORY_HELPER`].
const HIST_0: usize = 0x7B9_93F0;
const HIST_1: usize = 0x7B9_9400;

static FILLED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// While true, [`is_upscaling_hook`] answers `0` so [`BIND_FN`] and
    /// [`HISTORY_HELPER`] target the full-resolution output masks directly.
    static DIRECT_UAV: Cell<bool> = const { Cell::new(false) };
    /// Set by [`bind_for_own`] and consumed by [`history_for_own`] in the same
    /// own-upscaler render call.
    static USED_DIRECT: Cell<bool> = const { Cell::new(false) };
}

struct DirectGuard;

impl DirectGuard {
    fn enter() -> Self {
        DIRECT_UAV.with(|f| f.set(true));
        Self
    }
}

impl Drop for DirectGuard {
    fn drop(&mut self) {
        DIRECT_UAV.with(|f| f.set(false));
    }
}

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("mask resource bind", BIND_FN, &BIND_FN_CODE)?;
    d.relies_on("upscale size check", IS_UPSCALING, &IS_UPSCALING_CODE)?;
    d.relies_on("masks' history step", HISTORY, &HISTORY_CODE)?;
    d.relies_on(
        "masks' history helper",
        HISTORY_HELPER,
        &HISTORY_HELPER_CODE,
    )?;
    d.relies_on(
        "masks' compute dispatch",
        MASK_DISPATCH,
        &MASK_DISPATCH_CODE,
    )?;
    d.relies_on("console check", IS_SERIES_S, &IS_SERIES_S_CODE)?;
    d.retarget(
        "own upscaler's mask resource bind",
        BIND_CALL,
        BIND_CALL_CODE,
        bind_for_own as *const () as usize,
    )?;
    d.retarget(
        "mask UAV selection inside bind_mask_resources",
        BIND_UPSCALE_CALL,
        BIND_UPSCALE_CALL_CODE,
        is_upscaling_hook as *const () as usize,
    )?;
    d.retarget(
        "own upscaler's keeping of the masks' history",
        HISTORY_CALL,
        HISTORY_CALL_CODE,
        history_for_own as *const () as usize,
    )?;
    d.retarget(
        "mask SRV selection inside history helper",
        HISTORY_UPSCALE_CALL,
        HISTORY_UPSCALE_CALL_CODE,
        is_upscaling_hook as *const () as usize,
    )?;
    Ok("direct output-size masks in TAA2U with race-free scene-size history, on a Series S".into())
}

fn report() -> String {
    format!("{} frames' masks filled", FILLED.load(Relaxed))
}

/// SAFETY: caller guarantees `scene` is a valid non-null scene struct pointer
/// passed by `OWN_RENDER`.
unsafe fn output_views_ready(scene: usize) -> bool {
    let at = |off: usize| unsafe { *((scene + off) as *const usize) };
    let global = |rva: usize| unsafe { *(title(rva) as *const usize) };
    let dim = |rva: usize| unsafe { *(title(rva) as *const u32) };
    at(0x70) != 0
        && at(0x78) != 0
        && at(0x88) != 0
        && at(0x90) != 0
        && global(HIST_0) != 0
        && global(HIST_1) != 0
        && dim(RENDER_W) != 0
        && dim(RENDER_H) != 0
}

extern "win64" fn is_upscaling_hook() -> u8 {
    if DIRECT_UAV.with(Cell::get) {
        return 0;
    }
    // SAFETY: the title's own `is_upscaling()` function, no arguments.
    unsafe {
        let check: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_UPSCALING));
        check()
    }
}

extern "win64" fn bind_for_own(scene: usize) {
    // SAFETY: the title's own functions, called with the same `scene` pointer
    // as the call site at `BIND_CALL`.
    unsafe {
        let bind: extern "win64" fn(usize) = std::mem::transmute(title(BIND_FN));
        let is_series_s: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_SERIES_S));
        let is_upscaling: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_UPSCALING));
        if scene != 0 && is_series_s() != 0 && is_upscaling() != 0 && output_views_ready(scene) {
            let _guard = DirectGuard::enter();
            bind(scene);
            USED_DIRECT.with(|f| f.set(true));
        } else {
            USED_DIRECT.with(|f| f.set(false));
            bind(scene);
        }
    }
}

extern "win64" fn history_for_own(scene: usize) {
    // SAFETY: the title's own functions, called on the same thread and with
    // the same `scene` pointer as `HISTORY_CALL`.
    unsafe {
        let history: extern "win64" fn(usize) = std::mem::transmute(title(HISTORY));
        if !USED_DIRECT.with(|f| f.replace(false)) {
            history(scene);
            return;
        }
        let reset = *((scene + 0x3E) as *const u8);
        let active = *((scene + 0x60) as *const u8);
        if reset == 0 && active == 1 {
            let bind: extern "win64" fn(usize) = std::mem::transmute(title(BIND_FN));
            let dispatch: extern "win64" fn(u32, u32, u32) =
                std::mem::transmute(title(MASK_DISPATCH));
            let w = *(title(RENDER_W) as *const u32);
            let h = *(title(RENDER_H) as *const u32);
            // `DIRECT_UAV` is false here, so `bind` binds the untouched
            // scene-size scratch UAVs, `CS_TAA2_EntityMask` fills them with no
            // WAW race, and `history` copies them into next frame's history.
            bind(scene);
            dispatch(3, w, h);
            history(scene);
        }
        // Emit the title's own UAV->SRV (0x103) transitions for `[scene+0x70]`
        // and `[scene+0x88]` so the composite samples them in SRV state,
        // matching native Series X post-resolve state.
        let helper: extern "win64" fn(usize) = std::mem::transmute(title(HISTORY_HELPER));
        let _guard = DirectGuard::enter();
        helper(scene);
        FILLED.fetch_add(1, Relaxed);
    }
}
