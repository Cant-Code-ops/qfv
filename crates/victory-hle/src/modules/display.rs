//! The display and what the system shell does for a title: HDR mode, screen
//! timeout deferrals, launching URIs, screenshots.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_void};

use super::xgameruntime::{
    Guid, HRESULT, Interface, Methods, NOT_SUPPORTED, Object, add_ref, missing, put, text,
};

/// HDR mode; asked for with this interface id since 2020.
pub const HDR_PROVIDER: Guid = Guid::new(
    0x03f0_fe74,
    0xfdd9,
    0x4e5c,
    [0xb6, 0x30, 0xf9, 0x33, 0x9c, 0x47, 0xac, 0xc5],
);
pub const HDR_IID: Guid = Guid::new(
    0x35f0_7670,
    0x706e,
    0x4bfb,
    [0x94, 0x76, 0x09, 0x07, 0x98, 0xc5, 0xeb, 0xf3],
);
/// Launching URIs and screen timeout deferrals; the interface id is the
/// provider's.
pub const SHELL: Guid = Guid::new(
    0x1b33_9674,
    0x328d,
    0x4283,
    [0xa2, 0x00, 0x31, 0x71, 0xf1, 0x8d, 0x36, 0x39],
);
/// Screenshots and clips.
pub const CAPTURE_PROVIDER: Guid = Guid::new(
    0xa4f1_aee2,
    0x4bf1,
    0x4485,
    [0xb0, 0x08, 0xa7, 0xc2, 0x6d, 0x52, 0xac, 0x27],
);
/// As the title (2026) asks for it; it calls 0x28 (take a
/// screenshot) with the public API's arguments.
pub const CAPTURE_IID_2026: Guid = Guid::new(
    0x22e6_72d7,
    0xb4e3,
    0x406c,
    [0xbd, 0x50, 0x8f, 0x0d, 0x25, 0x23, 0x6f, 0x9e],
);

pub static HDR_OBJECT: Object = Object::new("hdr", &HDR_VTABLE);
pub static SHELL_OBJECT: Object = Object::new("shell", &SHELL_VTABLE);
pub static CAPTURE_OBJECT: Object = Object::new("capture", &CAPTURE_VTABLE);

pub const INTERFACES: &[Interface] = &[
    (HDR_PROVIDER, HDR_IID, &HDR_OBJECT),
    (SHELL, SHELL, &SHELL_OBJECT),
    (CAPTURE_PROVIDER, CAPTURE_IID_2026, &CAPTURE_OBJECT),
];

type This = *const Object;

/// `XDisplayHdrModeResult::Enabled`.
const HDR_ENABLED: u32 = 1;
/// `XDisplayHdrModeResult::Disabled`.
const HDR_DISABLED: u32 = 2;

/// `XDisplayTryEnableHdrMode(preference, info)`: 1 (enabled) when HDR10
/// output is on (Wave B, `VICTORY_HDR=auto|1|0`, victory-gpu's `hdr`: auto
/// follows the Windows desktop's HDR mode; Vulkan backend only), with
/// `XDisplayHdrModeInfo` (min, max and max full-frame tone-map luminance in
/// nits, three floats) from the desktop's output; else 2 (disabled: the
/// title renders SDR, as before). The answer and the levels are logged.
extern "system" fn try_enable_hdr(_: This, preference: u32, info: *mut c_void) -> u32 {
    match victory_gpu::hdr::try_enable(preference) {
        Some(levels) => {
            if !info.is_null() {
                // SAFETY: the title passes an `XDisplayHdrModeInfo` (three
                // floats) to fill, or null (it is optional).
                unsafe { info.cast::<[f32; 3]>().write_unaligned(levels) };
            }
            HDR_ENABLED
        }
        None => HDR_DISABLED,
    }
}

/// Nothing launches URIs for the title: no store, browser or console app
/// exists here, and the console's are online services.
extern "system" fn launch_uri(_: This, _user: *const c_void, uri: *const c_char) -> HRESULT {
    tracing::info!(uri = text(uri).unwrap_or_default(), "URI not launched");
    NOT_SUPPORTED
}

/// A deferral keeps the host display on, as on the console, through a
/// power request; the handle is that request.
#[cfg(windows)]
extern "system" fn acquire_deferral(_: This, out: *mut *mut c_void) -> HRESULT {
    use windows_sys::Win32::System::Power::{
        PowerCreateRequest, PowerRequestDisplayRequired, PowerSetRequest,
    };
    use windows_sys::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT,
    };
    if out.is_null() {
        return super::xasync::E_INVALIDARG;
    }
    let mut reason: Vec<u16> = "Title display deferral\0".encode_utf16().collect();
    let mut context = REASON_CONTEXT {
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        ..Default::default()
    };
    context.Reason.SimpleReasonString = reason.as_mut_ptr();
    // SAFETY: a valid context; the string is copied by the call.
    let request = unsafe { PowerCreateRequest(&context) };
    if request as isize == -1 {
        return last_error();
    }
    // SAFETY: the request we just created.
    if unsafe { PowerSetRequest(request, PowerRequestDisplayRequired) } == 0 {
        let hr = last_error();
        // SAFETY: as above; not handed out.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(request) };
        return hr;
    }
    put(out, request)
}

#[cfg(windows)]
extern "system" fn close_deferral(_: This, handle: *mut c_void) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Power::{PowerClearRequest, PowerRequestDisplayRequired};
    if !handle.is_null() {
        // SAFETY: a request from `acquire_deferral`.
        unsafe {
            PowerClearRequest(handle, PowerRequestDisplayRequired);
            CloseHandle(handle);
        }
    }
}

#[cfg(windows)]
fn last_error() -> HRESULT {
    // SAFETY: no preconditions.
    let code = unsafe { windows_sys::Win32::Foundation::GetLastError() };
    (0x8007_0000 | (code & 0xffff)) as i32
}

/// `XAppCaptureTakeScreenshotResult`: the capture's local id, a string, and
/// the formats it was saved in.
#[repr(C)]
struct Screenshot {
    local_id: [u8; 250],
    formats: u16,
}

const _: () = assert!(std::mem::size_of::<Screenshot>() == 252);

/// `XAppCaptureScreenshotFormatFlag::SDR`.
const SCREENSHOT_SDR: u16 = 1;

impl Screenshot {
    /// One saved as SDR under `id` (cut to fit, with its end).
    fn new(id: &str) -> Screenshot {
        let mut local_id = [0u8; 250];
        let n = id.len().min(local_id.len() - 1);
        local_id[..n].copy_from_slice(&id.as_bytes()[..n]);
        Screenshot {
            local_id,
            formats: SCREENSHOT_SDR,
        }
    }
}

/// Whether the title's screenshots are taken (`VICTORY_PHOTO_SAVE`, on; `=0`
/// / `off`: the call fails as if capture were unavailable, as it did).
fn photo_save_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| photo_save_for(std::env::var("VICTORY_PHOTO_SAVE").ok().as_deref()))
}

fn photo_save_for(env: Option<&str>) -> bool {
    !matches!(
        env.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("0" | "off")
    )
}

/// The folder the title's screenshots go to: `VICTORY_PHOTO_DIR`, else
/// `Pictures\QFV` in the user's folder.
fn photo_folder() -> Option<std::path::PathBuf> {
    photo_folder_for(
        std::env::var_os("VICTORY_PHOTO_DIR"),
        std::env::var_os("USERPROFILE"),
    )
}

fn photo_folder_for(
    dir: Option<std::ffi::OsString>,
    profile: Option<std::ffi::OsString>,
) -> Option<std::path::PathBuf> {
    if let Some(dir) = dir.filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    profile
        .filter(|p| !p.is_empty())
        .map(|p| std::path::PathBuf::from(p).join("Pictures").join("QFV"))
}

/// A screenshot's id from the local time: `2026-12-29_01-02-03-456`.
fn photo_id(t: [u16; 7]) -> String {
    let [year, month, day, hour, minute, second, ms] = t;
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}-{ms:03}")
}

/// Year, month, day, hour, minute, second and millisecond, local.
#[cfg(windows)]
fn local_time() -> [u16; 7] {
    // SAFETY: a plain struct of integers, zeroed, then filled by the call.
    let t = unsafe {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    [
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond,
        t.wMilliseconds,
    ]
}

#[cfg(not(windows))]
fn local_time() -> [u16; 7] {
    [0; 7]
}

/// `XAppCaptureTakeScreenshot` (the photo studio's save): the next frame
/// presented is saved as `<id>.png` in [`photo_folder`]
/// (`victory_gpu::save_next_frame`), and the title is told it was taken, in
/// SDR, under that id. Before, the call failed and the title said the photo
/// could not be saved. After ka1qux/clancy-larp (GPL-3.0-or-later), commit
/// 9b2007f1122a, `crates/clancy-hle/src/modules/display.rs`, and
/// recompdev/tequila (GPL-3.0-or-later), commit 054dedc77d by Marc Mas,
/// `crates/larp-hle/src/modules/display.rs` (the result's layout and its SDR
/// format). Written afresh; no code of them is used.
extern "system" fn take_screenshot(_: This, _user: *const c_void, result: *mut c_void) -> HRESULT {
    let folder = if photo_save_on() {
        photo_folder()
    } else {
        None
    };
    let Some(folder) = folder else {
        tracing::info!("screenshot not taken");
        return NOT_SUPPORTED;
    };
    let id = photo_id(local_time());
    let path = folder.join(format!("{id}.png"));
    tracing::info!(path = %path.display(), "screenshot asked for by the title");
    victory_gpu::save_next_frame(path);
    put(result.cast(), Screenshot::new(&id))
}

static HDR_VTABLE: Methods<5> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    missing::<3> as *const (),
    try_enable_hdr as *const (), // 0x20
]);

#[cfg(windows)]
static SHELL_VTABLE: Methods<6> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    launch_uri as *const (),       // 0x18
    acquire_deferral as *const (), // 0x20
    close_deferral as *const (),   // 0x28
]);
#[cfg(not(windows))]
static SHELL_VTABLE: Methods<4> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    launch_uri as *const (),
]);

// Slots past 0x28 answer "not implemented": a title that goes on to read a
// capture back must not call past the table.
static CAPTURE_VTABLE: Methods<16> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    missing::<3> as *const (),    // 0x18 diagnostic screenshot
    missing::<4> as *const (),    // 0x20 diagnostic clip
    take_screenshot as *const (), // 0x28
    missing::<6> as *const (),
    missing::<7> as *const (),
    missing::<8> as *const (),
    missing::<9> as *const (),
    missing::<10> as *const (),
    missing::<11> as *const (),
    missing::<12> as *const (),
    missing::<13> as *const (),
    missing::<14> as *const (),
    missing::<15> as *const (),
]);

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::modules::xgameruntime::{S_OK, method};

    #[test]
    fn sdr_and_display_deferrals() {
        type Hdr = extern "system" fn(This, u32, *mut c_void) -> u32;
        // Wave B: enabled exactly when HDR10 output is on for this run
        // (`VICTORY_HDR`, the desktop's mode), with the levels filled in;
        // disabled leaves the info alone. A null info is allowed.
        let on = victory_gpu::hdr::wanted();
        let mut info = [-1.0f32; 3];
        let got = method::<Hdr>(&HDR_OBJECT, 0x20)(&HDR_OBJECT, 0, info.as_mut_ptr().cast());
        if on {
            assert_eq!(got, HDR_ENABLED);
            let [min, max, ff] = info;
            assert!(
                min > 0.0 && max >= 100.0 && ff > 0.0 && ff <= max,
                "{info:?}"
            );
        } else {
            assert_eq!(got, HDR_DISABLED);
            assert_eq!(info, [-1.0; 3]);
        }
        assert_eq!(
            method::<Hdr>(&HDR_OBJECT, 0x20)(&HDR_OBJECT, 0, std::ptr::null_mut()),
            got
        );
        type Acquire = extern "system" fn(This, *mut *mut c_void) -> HRESULT;
        type Close = extern "system" fn(This, *mut c_void);
        let mut handle = std::ptr::null_mut();
        assert_eq!(
            method::<Acquire>(&SHELL_OBJECT, 0x20)(&SHELL_OBJECT, &mut handle),
            S_OK
        );
        assert!(!handle.is_null());
        method::<Close>(&SHELL_OBJECT, 0x28)(&SHELL_OBJECT, handle);
    }

    #[test]
    fn a_screenshot_is_named_and_said_to_be_sdr() {
        let s = Screenshot::new("2026-12-29_01-02-03-456");
        assert_eq!(&s.local_id[..23], b"2026-12-29_01-02-03-456");
        assert!(s.local_id[23..].iter().all(|b| *b == 0));
        assert_eq!(s.formats, SCREENSHOT_SDR);
        // A longer id is cut, and still ends.
        let long = "x".repeat(400);
        let s = Screenshot::new(&long);
        assert_eq!(s.local_id[248], b'x');
        assert_eq!(s.local_id[249], 0);
        assert_eq!(
            photo_id([2026, 12, 29, 1, 2, 3, 45]),
            "2026-12-29_01-02-03-045"
        );
    }

    #[test]
    fn screenshots_go_to_the_named_folder_or_pictures() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(
            photo_folder_for(os("D:\\shots"), os("C:\\Users\\a")),
            Some("D:\\shots".into())
        );
        assert_eq!(
            photo_folder_for(None, os("C:\\Users\\a")),
            Some(
                std::path::PathBuf::from("C:\\Users\\a")
                    .join("Pictures")
                    .join("QFV")
            )
        );
        assert_eq!(
            photo_folder_for(os(""), os("C:\\Users\\a")),
            Some(
                std::path::PathBuf::from("C:\\Users\\a")
                    .join("Pictures")
                    .join("QFV")
            )
        );
        assert_eq!(photo_folder_for(None, None), None);
        assert!(photo_save_for(None));
        assert!(photo_save_for(Some("1")));
        assert!(!photo_save_for(Some("0")));
        assert!(!photo_save_for(Some(" Off ")));
    }
}
