//! Hardened PS5 Pro graphics preset tiers, applied right after `presets.zmt`
//! deserializes into `CSettingsData` (`0x6F8` bytes) — before `settings.xml`
//! and `VICTORY_HOOK_SETTINGS_TIER` run.
//!
//! `VICTORY_GRAPHICS_PRESET=ps5-pro|ps5-pro:med-stream|ps5-pro:high-stream|ps5|stock|0`
//!
//! Default is off (opt-in preset, activated by the launcher's `"PS5 Pro"` pill
//! or CLI env var).
//!
//! Clean-room reimplementation following the design and findings of:
//! - PengVIn (`868b0c8`, GPL-3.0-or-later, `graphics_settings.rs`)
//! - Tequila (`b6a8cb5`, GPL-3.0-or-later)
//! - Clancy (`0b26ea64f`, GPL-3.0-or-later)
//! - `mmc/PS5-Pro-Preset` (`017ac15`, GPL-3.0)

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

use super::{Class, Draft, Hook, Image, Refused, title};

pub static HOOK: Hook = Hook {
    name: "graphics-preset",
    switch: "VICTORY_GRAPHICS_PRESET",
    class: Class::Tier,
    what: "hardened PS5 Pro engine quality tiers after preset deserialization",
    plan,
    live: None,
    report: None,
};

/// `parManager_DeserializeNode(mgr, node, structure, out, flag) -> u32`, called
/// inside `CSystemSettings_ApplyNamedPreset`.
const CALL_DESERIALIZE: usize = 0x1D7_06AA;
const CALL_DESERIALIZE_CODE: [u8; 5] = [0xE8, 0xE1, 0x8D, 0x30, 0x02];
const DESERIALIZE_FN: usize = 0x407_9490;

/// Parser structure descriptors (`parStructure`) in `game_scarlett_master.exe` 1.0.2.1.
const FW_GRAPHICS_DESC: usize = 0x6C3_7010;
const FW_GRAPHICS_TBL_RVA: usize = 0x6C3_6978;
const FW_GRAPHICS_SIZE: u32 = 0x80;
const FW_GRAPHICS_COUNT: u16 = 28;
const FW_GRAPHICS_BASE: u32 = 0x450;

const FW_ADVANCED_DESC: usize = 0x6C3_8580;
const FW_ADVANCED_TBL_RVA: usize = 0x6C3_7318;
const FW_ADVANCED_SIZE: u32 = 0x148;
const FW_ADVANCED_COUNT: u16 = 80;
const FW_ADVANCED_BASE: u32 = 0x4D0;

/// Common header offset inside both embedded sub-structs of `CSettingsData`.
const MEMBER_HEADER_BIAS: u32 = 0x0C;
const PAR_TBL_VER: u8 = 5;
const PAR_TYPE_ENUM: u8 = 0x0E;

/// Quality tier values in the title's enum.
const LOW: u32 = 0;
const MEDIUM: u32 = 1;
const HIGH: u32 = 2;
const ULTRA: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FieldSpec {
    label: &'static str,
    desc_rva: usize,
    base_off: u32,
    index: u16,
    hash: u32,
    abs_off: usize,
}

const fn gfx(label: &'static str, index: u16, hash: u32, abs_off: usize) -> FieldSpec {
    FieldSpec {
        label,
        desc_rva: FW_GRAPHICS_DESC,
        base_off: FW_GRAPHICS_BASE,
        index,
        hash,
        abs_off,
    }
}

const fn adv(label: &'static str, index: u16, hash: u32, abs_off: usize) -> FieldSpec {
    FieldSpec {
        label,
        desc_rva: FW_ADVANCED_DESC,
        base_off: FW_ADVANCED_BASE,
        index,
        hash,
        abs_off,
    }
}

/// Hardened PS5 Pro fixed tier writes.
///
/// NOTE: `globalIlluminationQuality` is intentionally **High (2)**, never
/// Ultra (3), which causes white outdoor fog.
const PS5_PRO_FIXED: [(FieldSpec, u32); 14] = [
    (adv("bvh", 2, 0x6308_04F1, 0x4F8), ULTRA),
    (gfx("gi", 14, 0x088B_16FA, 0x4A8), HIGH),
    (gfx("refl", 21, 0xE8ED_5F16, 0x4C4), HIGH),
    (gfx("dir_shadow", 12, 0x2ACE_D5F9, 0x4A0), HIGH),
    (gfx("local_shadow", 18, 0x82FB_A7F0, 0x4B8), HIGH),
    (adv("soft_shadow", 49, 0x335F_99CF, 0x5AC), HIGH),
    (gfx("lighting", 17, 0xA783_E57D, 0x4B4), HIGH),
    (gfx("particle", 20, 0x07E0_9260, 0x4C0), HIGH),
    (gfx("sss", 22, 0x76E4_A5A4, 0x4C8), HIGH),
    (adv("fur", 9, 0x7F0D_BEE6, 0x514), HIGH),
    (adv("pom", 37, 0xAA0A_86F2, 0x584), HIGH),
    (adv("alpha_shadow", 44, 0x007D_B903, 0x59C), HIGH),
    (adv("grass_shadow", 46, 0x6DD5_8BC1, 0x5A4), HIGH),
    (adv("weapon_tex", 74, 0xFDA6_64E0, 0x610), HIGH),
];

/// Controlled separately by `ps5-pro` / `ps5-pro:med-stream` (Medium) vs
/// `ps5-pro:high-stream` (High).
const TEXTURE_STREAMING: FieldSpec = adv("tex_stream", 29, 0xF4E9_3D4C, 0x564);

/// Fields explicitly left untouched (validated so layout mismatches fail safe):
/// RT shadows stay clamped at Low; ped/pedProp/vehicle max textures stay at
/// console Ultra.
const UNTOUCHED_VALIDATED: [FieldSpec; 5] = [
    adv("rt_dir_shadow", 38, 0x8705_A3E2, 0x588),
    adv("rt_local_shadow", 39, 0xDBFC_D010, 0x58C),
    adv("ped_tex", 35, 0xA8D2_E681, 0x57C),
    adv("ped_prop_tex", 36, 0xB449_51E0, 0x580),
    adv("veh_tex", 60, 0x9BA9_F5BD, 0x5D8),
];

/// Parsed preset mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Off,
    StockPs5,
    Ps5Pro { stream_quality: u32 },
}

pub fn parse(value: &str) -> Result<Preset, Refused> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "" | "0" | "off" | "false" | "no" | "stock" => Ok(Preset::Off),
        "ps5" => Ok(Preset::StockPs5),
        "ps5-pro" | "ps5-pro:med-stream" => Ok(Preset::Ps5Pro {
            stream_quality: MEDIUM,
        }),
        "ps5-pro:high-stream" => Ok(Preset::Ps5Pro {
            stream_quality: HIGH,
        }),
        _ => Err(Refused::Value(format!(
            "{value}: expected ps5-pro, ps5-pro:med-stream, ps5-pro:high-stream, ps5, stock, or 0"
        ))),
    }
}

/// Whether `VICTORY_GRAPHICS_PRESET` asks for the hardened PS5 Pro preset
/// (and therefore needs the enlarged render target heap & alias pool).
pub fn wants_heavy_pools() -> bool {
    std::env::var(HOOK.switch)
        .ok()
        .is_some_and(|v| matches!(parse(&v), Ok(Preset::Ps5Pro { .. })))
}

static HEAVY_POOLS_OK: AtomicBool = AtomicBool::new(true);
static STREAM_QUALITY: AtomicU8 = AtomicU8::new(MEDIUM as u8);
static SAID: AtomicBool = AtomicBool::new(false);

/// Disarms the `ps5-pro` tier upgrade hook when `grow_pools` could not enlarge
/// the title's pools, so the title never OOM-crashes on boot.
pub fn refuse_heavy_pools() {
    HEAVY_POOLS_OK.store(false, Relaxed);
}

fn read_u8(image: Image, at: usize) -> Option<u8> {
    image.bytes(at, 1).map(|b| b[0])
}

fn read_u16(image: Image, at: usize) -> Option<u16> {
    image.bytes(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(image: Image, at: usize) -> Option<u32> {
    image
        .bytes(at, 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_u64(image: Image, at: usize) -> Option<u64> {
    image
        .bytes(at, 8)
        .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn validate_desc_header(
    image: Image,
    what: &'static str,
    desc_rva: usize,
    tbl_rva: usize,
    struct_size: u32,
    member_count: u16,
) -> Result<usize, Refused> {
    let got_tbl = read_u64(image, desc_rva + 0x08).ok_or(Refused::Outside(what, desc_rva))?;
    let got_size = read_u32(image, desc_rva + 0x14).ok_or(Refused::Outside(what, desc_rva))?;
    // At runtime Windows ASLR relocates pointers in `.rdata`/`.data` to `image.base + rva`,
    // whereas offline dry-run images keep the preferred image base (`image.base` = `0x1_4000_0000`).
    let expected_tbl_va = (image.base as u64).wrapping_add(tbl_rva as u64);
    if got_tbl != expected_tbl_va || got_size != struct_size {
        return Err(Refused::Differs(what, desc_rva));
    }
    let got_ver = read_u8(image, tbl_rva).ok_or(Refused::Outside(what, tbl_rva))?;
    let got_count = read_u16(image, tbl_rva + 1).ok_or(Refused::Outside(what, tbl_rva))?;
    if got_ver != PAR_TBL_VER || got_count != member_count {
        return Err(Refused::Differs(what, tbl_rva));
    }
    Ok(tbl_rva)
}

fn validate_field(image: Image, tbl_rva: usize, spec: &FieldSpec) -> Result<(), Refused> {
    let entry_off = read_u16(image, tbl_rva + 3 + 2 * usize::from(spec.index))
        .ok_or(Refused::Outside(spec.label, tbl_rva))?;
    let entry_rva = tbl_rva + usize::from(entry_off);
    let got_hash =
        read_u32(image, entry_rva + 0x18).ok_or(Refused::Outside(spec.label, entry_rva))?;
    let got_type =
        read_u8(image, entry_rva + 0x1C).ok_or(Refused::Outside(spec.label, entry_rva))?;
    let got_mem = read_u32(image, spec.desc_rva + 0x1E + 4 * usize::from(spec.index))
        .ok_or(Refused::Outside(spec.label, spec.desc_rva))?;
    let got_abs = (spec.base_off + MEMBER_HEADER_BIAS + got_mem) as usize;
    if got_hash != spec.hash || got_type != PAR_TYPE_ENUM || got_abs != spec.abs_off {
        return Err(Refused::Differs(spec.label, spec.abs_off));
    }
    Ok(())
}

fn validate_all(image: Image) -> Result<(), Refused> {
    let gfx_tbl = validate_desc_header(
        image,
        "FW_GRAPHICS",
        FW_GRAPHICS_DESC,
        FW_GRAPHICS_TBL_RVA,
        FW_GRAPHICS_SIZE,
        FW_GRAPHICS_COUNT,
    )?;
    let adv_tbl = validate_desc_header(
        image,
        "FW_ADVANCED",
        FW_ADVANCED_DESC,
        FW_ADVANCED_TBL_RVA,
        FW_ADVANCED_SIZE,
        FW_ADVANCED_COUNT,
    )?;
    let check = |spec: &FieldSpec| {
        let tbl = if spec.desc_rva == FW_GRAPHICS_DESC {
            gfx_tbl
        } else {
            adv_tbl
        };
        validate_field(image, tbl, spec)
    };
    for (spec, _) in &PS5_PRO_FIXED {
        check(spec)?;
    }
    check(&TEXTURE_STREAMING)?;
    for spec in &UNTOUCHED_VALIDATED {
        check(spec)?;
    }
    Ok(())
}

fn plan(d: &mut Draft, value: &str) -> Result<String, Refused> {
    match parse(value)? {
        Preset::Off => Err(Refused::NotNeeded("stock preset requested")),
        Preset::StockPs5 => Err(Refused::NotNeeded(
            "ps5 alias keeps stock Series X console tiers",
        )),
        Preset::Ps5Pro { stream_quality } => {
            if !HEAVY_POOLS_OK.load(Relaxed) {
                return Err(Refused::NotNeeded(
                    "render pools could not be grown for ps5-pro",
                ));
            }
            validate_all(d.image)?;
            let hook = deserialize_hook as *const () as usize;
            d.retarget(
                "preset deserialize",
                CALL_DESERIALIZE,
                CALL_DESERIALIZE_CODE,
                hook,
            )?;
            STREAM_QUALITY.store(stream_quality as u8, Relaxed);
            let stream_name = tier_name(stream_quality);
            Ok(format!(
                "PS5 Pro tiers (bvh:ultra, gi:high, rest:high, stream:{stream_name}, rt-shadows:low, char/veh-tex:ultra)"
            ))
        }
    }
}

fn tier_name(v: u32) -> &'static str {
    match v {
        LOW => "low",
        MEDIUM => "medium",
        HIGH => "high",
        ULTRA => "ultra",
        _ => "custom",
    }
}

/// Applies the hardened PS5 Pro tiers directly to a `CSettingsData` (`0x6F8` bytes) buffer.
///
/// # Safety
/// `out` must point to a valid, writable `CSettingsData` struct of at least `0x6F8` bytes.
unsafe fn apply_ps5_pro(out: usize, stream_quality: u32) {
    for (spec, value) in &PS5_PRO_FIXED {
        // SAFETY: validated offset inside CSettingsData (`0x6F8` bytes).
        unsafe { ((out + spec.abs_off) as *mut u32).write(*value) };
    }
    // SAFETY: validated offset inside CSettingsData (`0x6F8` bytes).
    unsafe { ((out + TEXTURE_STREAMING.abs_off) as *mut u32).write(stream_quality) };
}

extern "win64" fn deserialize_hook(
    manager: usize,
    node: usize,
    structure: usize,
    out: usize,
    flag: u8,
) -> u32 {
    // SAFETY: the title's own function, called with its exact win64 signature.
    let run: extern "win64" fn(usize, usize, usize, usize, u8) -> u32 =
        unsafe { std::mem::transmute(title(DESERIALIZE_FN)) };
    let ret = run(manager, node, structure, out, flag);
    if (ret & 0xFF) != 0 && out != 0 && HEAVY_POOLS_OK.load(Relaxed) {
        let stream_quality = u32::from(STREAM_QUALITY.load(Relaxed));
        // SAFETY: `parManager_DeserializeNode` just succeeded into `out` (`CSettingsData`).
        unsafe { apply_ps5_pro(out, stream_quality) };
        if !SAID.swap(true, Relaxed) {
            tracing::info!(
                preset = "ps5-pro",
                bvh = "ultra",
                gi = "high",
                refl = "high",
                dir_shadow = "high",
                local_shadow = "high",
                soft_shadow = "high",
                lighting = "high",
                particle = "high",
                sss = "high",
                fur = "high",
                pom = "high",
                alpha_shadow = "high",
                grass_shadow = "high",
                weapon_tex = "high",
                tex_stream = tier_name(stream_quality),
                rt_shadows = "low (clamped)",
                char_veh_tex = "ultra (console)",
                "graphics preset applied"
            );
        }
    }
    ret
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_presets() {
        assert_eq!(
            parse("ps5-pro"),
            Ok(Preset::Ps5Pro {
                stream_quality: MEDIUM
            })
        );
        assert_eq!(
            parse("PS5-PRO:MED-STREAM"),
            Ok(Preset::Ps5Pro {
                stream_quality: MEDIUM
            })
        );
        assert_eq!(
            parse("ps5-pro:high-stream"),
            Ok(Preset::Ps5Pro {
                stream_quality: HIGH
            })
        );
        assert_eq!(parse("ps5"), Ok(Preset::StockPs5));
        for off in ["", "0", "off", "false", "no", "stock"] {
            assert_eq!(parse(off), Ok(Preset::Off), "{off:?}");
        }
        for bad in ["ps5-ultra", "ultra", "ps5-pro:low-stream", "1"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn field_offsets_are_unique_aligned_and_in_bounds() {
        const CSETTINGS_SIZE: usize = 0x6F8;
        let mut all: Vec<FieldSpec> = PS5_PRO_FIXED.iter().map(|(s, _)| *s).collect();
        all.push(TEXTURE_STREAMING);
        all.extend(UNTOUCHED_VALIDATED);
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.abs_off % 4, 0, "{}", a.label);
            assert!(a.abs_off + 4 <= CSETTINGS_SIZE, "{}", a.label);
            for b in &all[i + 1..] {
                assert_ne!(a.abs_off, b.abs_off, "{} vs {}", a.label, b.label);
                assert_ne!(a.hash, b.hash, "{} vs {}", a.label, b.label);
            }
        }
        // GI must never be Ultra (causes white outdoor fog).
        let (_, gi_val) = PS5_PRO_FIXED.iter().find(|(s, _)| s.label == "gi").unwrap();
        assert_eq!(*gi_val, HIGH);
    }

    #[test]
    fn apply_writes_only_expected_fields() {
        let mut buf = vec![0xAAu8; 0x6F8];
        // SAFETY: properly sized writable buffer.
        unsafe { apply_ps5_pro(buf.as_mut_ptr() as usize, MEDIUM) };
        let read = |off: usize| u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        for (spec, val) in &PS5_PRO_FIXED {
            assert_eq!(read(spec.abs_off), *val, "{}", spec.label);
        }
        assert_eq!(read(TEXTURE_STREAMING.abs_off), MEDIUM);
        // Untouched fields must retain sentinel value.
        for spec in &UNTOUCHED_VALIDATED {
            assert_eq!(read(spec.abs_off), 0xAAAA_AAAA, "{}", spec.label);
        }
    }

    #[test]
    fn validate_desc_header_respects_aslr_relocated_base() {
        let mut img = vec![0u8; 0x200];
        let aslr_base: usize = 0x7FFC_BC5F_0000;
        let desc_rva: usize = 0x40;
        let tbl_rva: usize = 0x100;
        let relocated_tbl = (aslr_base as u64) + (tbl_rva as u64);
        img[desc_rva + 0x08..desc_rva + 0x10].copy_from_slice(&relocated_tbl.to_le_bytes());
        img[desc_rva + 0x14..desc_rva + 0x18].copy_from_slice(&FW_GRAPHICS_SIZE.to_le_bytes());
        img[tbl_rva] = PAR_TBL_VER;
        img[tbl_rva + 1..tbl_rva + 3].copy_from_slice(&FW_GRAPHICS_COUNT.to_le_bytes());

        let image = Image::copy(aslr_base, &img);
        assert_eq!(
            validate_desc_header(
                image,
                "FW_GRAPHICS",
                desc_rva,
                tbl_rva,
                FW_GRAPHICS_SIZE,
                FW_GRAPHICS_COUNT
            ),
            Ok(tbl_rva)
        );
        // Unrelocated preferred VA must fail when image.base is relocated.
        let wrong_base = Image::copy(0x1_4000_0000, &img);
        assert_eq!(
            validate_desc_header(
                wrong_base,
                "FW_GRAPHICS",
                desc_rva,
                tbl_rva,
                FW_GRAPHICS_SIZE,
                FW_GRAPHICS_COUNT
            ),
            Err(Refused::Differs("FW_GRAPHICS", desc_rva))
        );
    }
}
