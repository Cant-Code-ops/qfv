//! The highlight masks of a Series S that upscales with the title's own
//! upscaler.
//!
//! The title draws what it highlights (the focus view's objects, a throw's
//! arc, a scanned vehicle, a shop's weapon) into two masks at the scene's
//! size, and its composite, at the output's size, reads two masks of that
//! size. On a Series S the title upscales with FidelityFX, and FidelityFX's
//! render is what fills the larger pair from the smaller, as its last step.
//! Here a Series S upscales with the title's own upscaler (FidelityFX's
//! shaders do not translate), whose render has no such step: the composite
//! read masks that nothing ever wrote, which showed whatever else had
//! lived in their memory.
//!
//! The own upscaler's render now ends with that step, on a Series S. It
//! takes the same argument as the render it is taken from, and what it
//! works with is set up by both upscalers.
//!
//! The step upscales the masks against their own history, and ends by
//! keeping its result as the next frame's history. The own upscaler's
//! render keeps that history too, part way through: here that would be
//! before the step, of masks the frame has not filled yet, and the step
//! then upscaled against a stale history, which left the highlights' edges
//! in steps. On a Series S the render's own keeping is left out, and the
//! step's is the only one.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "highlight-masks",
    switch: "VICTORY_FIX_HIGHLIGHT_MASKS",
    class: Class::Fix,
    what: "a Series S's highlight masks are filled under the title's own upscaler",
    plan,
    live: None,
    report: Some(report),
};

/// The own upscaler's render: `(rcx upscaler, rdx result, r8 scene) -> rax`.
const RENDER: usize = 0x28F_1EA0;
/// `push r15 ; push r14 ; push r13`.
const RENDER_CODE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// FidelityFX's last step, `(rcx scene)`: the two masks at the output's
/// size, from those at the scene's.
const MASKS: usize = 0x28F_0D50;
const MASKS_CODE: [u8; 13] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE, 0xE8, 0x13, 0x00, 0x00, 0x00,
];
/// Where FidelityFX's render calls it: `mov rcx, rbx ; call`.
const MASKS_CALL: usize = 0x28F_055F;
const MASKS_CALL_CODE: [u8; 8] = [0x48, 0x89, 0xD9, 0xE8, 0xE9, 0x07, 0x00, 0x00];
/// Where the own upscaler's render keeps the masks' history:
/// `call` to `(rcx scene)`.
const HISTORY_CALL: usize = 0x28F_3B30;
const HISTORY_CALL_CODE: [u8; 5] = [0xE8, 0x2B, 0xD8, 0xFF, 0xFF];
/// What it calls: the second half of [`MASKS`].
const HISTORY: usize = 0x28F_1360;
const HISTORY_CODE: [u8; 8] = [0x48, 0x83, 0xEC, 0x28, 0x80, 0x79, 0x3E, 0x00];
/// Whether the console is a Series S: `() -> al`.
const IS_SERIES_S: usize = 0x7_5140;
const IS_SERIES_S_CODE: [u8; 10] = [0x48, 0x83, 0xEC, 0x28, 0x8B, 0x0D, 0xE2, 0x39, 0xD9, 0x06];

/// The render's displaced start, which goes on into the title's render.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static FILLED: AtomicU64 = AtomicU64::new(0);

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("masks' step", MASKS, &MASKS_CODE)?;
    d.relies_on(
        "masks' step in FidelityFX's render",
        MASKS_CALL,
        &MASKS_CALL_CODE,
    )?;
    d.relies_on("console check", IS_SERIES_S, &IS_SERIES_S_CODE)?;
    let original = d.detour(
        "own upscaler's render",
        RENDER,
        &RENDER_CODE,
        render as *const () as usize,
    )?;
    ORIGINAL.store(original, Relaxed);
    d.relies_on("masks' history step", HISTORY, &HISTORY_CODE)?;
    d.retarget(
        "own upscaler's keeping of the masks' history",
        HISTORY_CALL,
        HISTORY_CALL_CODE,
        history as *const () as usize,
    )?;
    Ok("after the own upscaler's render, on a Series S".into())
}

fn report() -> String {
    format!("{} frames' masks filled", FILLED.load(Relaxed))
}

extern "win64" fn render(upscaler: usize, result: usize, scene: usize) -> usize {
    // SAFETY: the title's own functions, called as the title calls them;
    // `ORIGINAL` was set when the detour was planned, before any title code.
    unsafe {
        let own: extern "win64" fn(usize, usize, usize) -> usize =
            std::mem::transmute(ORIGINAL.load(Relaxed));
        let answer = own(upscaler, result, scene);
        let is_series_s: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_SERIES_S));
        if scene != 0 && is_series_s() != 0 {
            let masks: extern "win64" fn(usize) = std::mem::transmute(title(MASKS));
            masks(scene);
            FILLED.fetch_add(1, Relaxed);
        }
        answer
    }
}

/// In place of the own render's keeping of the masks' history: on a Series
/// S nothing, as [`render`] runs the masks' step afterwards, which keeps it.
extern "win64" fn history(scene: usize) {
    // SAFETY: the title's own functions, called as the title calls them.
    unsafe {
        let is_series_s: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_SERIES_S));
        if is_series_s() == 0 {
            let keep: extern "win64" fn(usize) = std::mem::transmute(title(HISTORY));
            keep(scene);
        }
    }
}
