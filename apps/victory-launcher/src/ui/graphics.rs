//! The Graphics tab: the presets, and the switches the game reads from its
//! `settings.xml` (shadows, detail, water and effects).

use rune::{El, col, row, text};

use crate::app::{App, shift_label};
use crate::config::Console;
use crate::graphics::{
    self, AiTier, AnisotropicFiltering, FogTier, GiTier, GraphicsPreset, RtTier, ShadowTier,
    VisualTierScale, WaterReflectionRes,
};
use crate::theme::ty;

use super::icons;
use super::widgets::{
    self, Btn, Look, Range, act, button, enum_segments, enum_select, path_line, pill, section,
    segmented, setting, slider, toggle_row,
};

pub fn page(s: &App, l: &Look, layer: &mut Vec<El>, width: f32) -> El {
    let page = col().gap(18.0).child(presets(s, l));
    if width >= 920.0 {
        // Two lanes of cards.
        page.child(
            row()
                .key("lanes")
                .w_full()
                .gap(16.0)
                .items_start()
                .child(
                    col()
                        .key("lane-a")
                        .grow(1.0)
                        .flex_basis(0.0)
                        .shrink()
                        .gap(16.0)
                        .child(world_cpu(s, l))
                        .child(lighting(s, l))
                        .child(effects(s, l, layer)),
                )
                .child(
                    col()
                        .key("lane-b")
                        .grow(1.0)
                        .flex_basis(0.0)
                        .shrink()
                        .gap(16.0)
                        .child(engine_quality(s, l))
                        .child(detail(s, l, layer))
                        .child(game_file(s, l)),
                ),
        )
    } else {
        page.child(world_cpu(s, l))
            .child(engine_quality(s, l))
            .child(lighting(s, l))
            .child(detail(s, l, layer))
            .child(effects(s, l, layer))
            .child(game_file(s, l))
    }
}

fn presets(s: &App, l: &Look) -> El {
    let p = l.p;
    let current = s.s.graphics_preset();
    let mut pills = row().key("preset-pills").w_full().gap(8.0).flex_wrap();
    for x in GraphicsPreset::ALL {
        pills = pills.child(pill(
            &format!("preset-{}", x.label().to_lowercase().replace(' ', "-")),
            x.label(),
            current == x,
            true,
            move |s: &mut App| x.apply(&mut s.s),
        ));
    }
    // Not a choice: lit when the controls below match no preset.
    pills = pills.child(pill(
        "preset-custom",
        GraphicsPreset::Custom.label(),
        current == GraphicsPreset::Custom,
        false,
        |_: &mut App| {},
    ));
    let body = col()
        .key("preset-body")
        .w_full()
        .gap(9.0)
        .child(pills)
        .child(
            text(current.blurb())
                .key("preset-blurb")
                .font(ty::BODY)
                .color(p.text_secondary)
                .wrap()
                .w_full(),
        );
    section(
        l,
        "presets",
        "Graphics preset",
        None,
        vec![widgets::block("preset-row", body)],
    )
}

fn world_cpu(s: &App, l: &Look) -> El {
    let st = &s.s;
    let pop = st.population_pct();
    let series_x = st.console == Console::SeriesX;
    let rows = vec![
        setting(
            "population-row",
            "Population density",
            "Moving cars, parked cars, and pedestrians. High CPU impact (~14-17% city FPS at 50-70%), zero shader loss.",
            slider(
                "population",
                "Population density",
                Range {
                    min: *graphics::POPULATION_PCT.start() as f64,
                    max: *graphics::POPULATION_PCT.end() as f64,
                    step: 5.0,
                },
                pop as f64,
                format!("{pop}%"),
                true,
                |s| s.s.population_pct() as f64,
                |s, v| s.s.population_pct = v.round() as u32,
            ),
        ),
        setting(
            "series-s-lod-row",
            "Series S shadow & RT LODs",
            if series_x {
                "Shorter LOD distances for shadow and RT views while keeping Series X player-view detail. Med CPU gain (+2 FPS / -3.6 ms p99), negligible visual loss."
            } else {
                "Already active when using the Xbox Series S console model."
            },
            widgets::toggle(
                "series-s-lod-switch",
                "Series S shadow & RT LODs",
                st.series_s_lod,
                series_x,
                |s| s.s.series_s_lod = !s.s.series_s_lod,
            ),
        ),
        setting(
            "ai-tier-row",
            "AI update rate",
            "Lowers NPC AI tick rate (25 -> 10 Hz at Low). Low-Med CPU gain (-3 ms p99), no visual change.",
            enum_segments(
                "ai-tier",
                "AI update rate",
                268.0,
                &AiTier::ALL,
                |t| t.label().to_owned(),
                st.ai_tier,
                true,
                |s, t| s.s.ai_tier = t,
            ),
        ),
    ];
    section(l, "world-cpu", "World & CPU", None, rows)
}

fn engine_quality(s: &App, l: &Look) -> El {
    let g = &s.s.graphics;
    let rows = vec![
        toggle_row(
            "ps5-pro-tiers",
            "PS5 Pro engine tiers",
            "BVH Ultra and High GI/reflections/shadows (grows render pools). Low GPU cost (+0.3-1 ms), +0.4-0.8 GB VRAM, high visual upgrade.",
            g.ps5_pro_tiers,
            |s| s.s.graphics.ps5_pro_tiers = !s.s.graphics.ps5_pro_tiers,
        ),
        setting(
            "gi-tier-row",
            "Global illumination tier",
            "Probes and GI passes. Low GPU (~1 ms), Med VRAM (-0.5 GB) when lowered; ~0 FPS city CPU gain.",
            enum_segments(
                "gi-tier",
                "Global illumination tier",
                210.0,
                &GiTier::ALL,
                |t| t.label().to_owned(),
                g.gi_tier,
                true,
                |s, t| s.s.graphics.gi_tier = t,
            ),
        ),
        setting(
            "rt-tier-row",
            "Ray tracing detail tier",
            "RT BVH scene range. Med CPU (+2 FPS / -3 ms p99) and -0.3 GB VRAM at Low; shorter RT reflection range.",
            enum_segments(
                "rt-tier",
                "Ray tracing detail tier",
                252.0,
                &RtTier::ALL,
                |t| t.label().to_owned(),
                g.rt_tier,
                true,
                |s, t| s.s.graphics.rt_tier = t,
            ),
        ),
        setting(
            "shadow-tier-row",
            "Shadow map quality",
            "Sun, lamp, soft filter, and grass shadow tiers. Med CPU (-300 draws) at Low; chunkier shadow edges.",
            enum_segments(
                "shadow-tier",
                "Shadow map quality",
                210.0,
                &ShadowTier::ALL,
                |t| t.label().to_owned(),
                g.shadow_tier,
                true,
                |s, t| s.s.graphics.shadow_tier = t,
            ),
        ),
        setting(
            "fog-tier-row",
            "Volumetrics & ambient tier",
            "Volumetric lighting, ray-march, and ambient volume tiers. Low GPU, Low-Med VRAM when lowered.",
            enum_segments(
                "fog-tier",
                "Volumetrics & ambient tier",
                210.0,
                &FogTier::ALL,
                |t| t.label().to_owned(),
                g.fog_tier,
                true,
                |s, t| s.s.graphics.fog_tier = t,
            ),
        ),
        setting(
            "visual-scale-row",
            "Light & probe distances",
            "Scales world light probe budget and far light distances. Low CPU/GPU relief in dense night scenes.",
            enum_segments(
                "visual-scale",
                "Light & probe distances",
                210.0,
                &VisualTierScale::ALL,
                |t| t.label().to_owned(),
                g.visual_tier_scale,
                true,
                |s, t| s.s.graphics.visual_tier_scale = t,
            ),
        ),
    ];
    section(l, "engine-quality", "Engine quality", None, rows)
}

fn lighting(s: &App, l: &Look) -> El {
    let p = l.p;
    let g = &s.s.graphics;
    let mut rows = Vec::new();
    if !s.s.ray_tracing {
        rows.push(
            row()
                .key("rt-off")
                .w_full()
                .py(10.0)
                .gap(12.0)
                .center_y()
                .child(
                    text("Ray-traced shadow options below require ray tracing.")
                        .key("rt-off-note")
                        .grow(1.0)
                        .shrink()
                        .font(ty::SMALL)
                        .color(p.caution)
                        .wrap(),
                )
                .child(act(
                    button(
                        "rt-enable",
                        "Turn on ray tracing",
                        Some(&icons::BOLT),
                        Btn::Neutral,
                    ),
                    true,
                    |s: &mut App, _| s.s.ray_tracing = true,
                )),
        );
    }
    rows.push(toggle_row(
        "rt-dynamic",
        "Ray-traced dynamic shadows",
        "Low CPU/GPU impact (~0.4 ms). Keep on for dynamic object shadows.",
        g.rt_dynamic_shadows,
        |s| s.s.graphics.rt_dynamic_shadows = !s.s.graphics.rt_dynamic_shadows,
    ));
    rows.push(toggle_row(
        "rt-lod",
        "Ray-traced LOD light shadows",
        "Shadows from distant lights. Negligible GPU cost on RTX 50-series.",
        g.rt_lod_light_shadows,
        |s| s.s.graphics.rt_lod_light_shadows = !s.s.graphics.rt_lod_light_shadows,
    ));
    rows.push(toggle_row(
        "alpha-tinted",
        "Alpha-tinted shadows",
        "Colored shadows through translucent surfaces. Negligible GPU cost.",
        g.shadow_alpha_tinted_shadows,
        |s| s.s.graphics.shadow_alpha_tinted_shadows = !s.s.graphics.shadow_alpha_tinted_shadows,
    ));
    rows.push(toggle_row(
        "long-shadows",
        "Long shadows",
        "Extended sun shadows at low angles. Negligible GPU cost.",
        g.shadow_long_shadows,
        |s| s.s.graphics.shadow_long_shadows = !s.s.graphics.shadow_long_shadows,
    ));
    rows.push(toggle_row(
        "particle-shadows",
        "Particle shadows",
        "Shadows cast by smoke and effects. Negligible GPU cost.",
        g.shadow_particle_shadows,
        |s| s.s.graphics.shadow_particle_shadows = !s.s.graphics.shadow_particle_shadows,
    ));
    let samples = |n: u32| {
        if n == 0 {
            "Off".to_owned()
        } else {
            format!("{n} samples")
        }
    };
    let labels: Vec<String> = graphics::SSRO_SAMPLES.iter().map(|n| samples(*n)).collect();
    rows.push(setting(
        "ssro-row",
        "Ambient occlusion samples",
        "Negligible GPU cost on RTX 50-series (~0.1 ms across 0/2/4 samples).",
        segmented(
            "ssro",
            "Ambient occlusion samples",
            244.0,
            &labels,
            graphics::SSRO_SAMPLES
                .iter()
                .position(|n| *n == g.ssro_sample_count),
            true,
            |s: &mut App, i: usize| {
                if let Some(n) = graphics::SSRO_SAMPLES.get(i) {
                    s.s.graphics.ssro_sample_count = *n;
                }
            },
        ),
    ));
    section(l, "lighting", "Ray tracing & shadows", None, rows)
}

fn detail(s: &App, l: &Look, layer: &mut Vec<El>) -> El {
    let g = &s.s.graphics;
    let span = |r: &std::ops::RangeInclusive<f64>, step: f64| Range {
        min: *r.start(),
        max: *r.end(),
        step,
    };
    let mut rows = Vec::new();
    rows.push(setting(
        "grass-row",
        "Grass detail",
        "Low GPU impact; lowering trims distant grass and saves modest VRAM.",
        slider(
            "grass",
            "Grass detail",
            span(&graphics::GRASS_LOD, 0.05),
            g.grass_lod,
            format!("{:.2}", g.grass_lod),
            true,
            |s| s.s.graphics.grass_lod,
            |s, v| s.s.graphics.grass_lod = (v * 100.0).round() / 100.0,
        ),
    ));
    rows.push(setting(
        "lod-row",
        "Level of detail scale",
        "Med CPU & VRAM impact: 0.7 gains ~2-3 FPS (-5 ms p99, -400 MB VRAM) in city; 1.3 adds ~450 draws.",
        slider(
            "lod",
            "Level of detail scale",
            span(&graphics::LOD_SCALE, 0.05),
            g.lod_scale,
            format!("{:.2}", g.lod_scale),
            true,
            |s| s.s.graphics.lod_scale,
            |s, v| s.s.graphics.lod_scale = (v * 100.0).round() / 100.0,
        ),
    ));
    rows.push(toggle_row(
        "tree-tessellation",
        "Tree tessellation",
        "Adds geometric detail to trees. Negligible GPU cost on RTX 50-series.",
        g.tree_tessellation_enabled,
        |s| s.s.graphics.tree_tessellation_enabled = !s.s.graphics.tree_tessellation_enabled,
    ));
    rows.push(toggle_row(
        "damage-models",
        "Vehicle damage models",
        "Mesh deformation on crashes. Negligible FPS impact.",
        g.damage_models_enabled,
        |s| s.s.graphics.damage_models_enabled = !s.s.graphics.damage_models_enabled,
    ));
    rows.push(setting(
        "vehicle-hd-row",
        "HD vehicles",
        "Max vehicles drawn at full detail. Low CPU/VRAM impact (2 stock, 4 Ultra).",
        slider(
            "vehicle-hd",
            "HD vehicles",
            Range {
                min: *graphics::VEHICLE_HD.start() as f64,
                max: *graphics::VEHICLE_HD.end() as f64,
                step: 1.0,
            },
            g.vehicle_hd_count as f64,
            g.vehicle_hd_count.to_string(),
            true,
            |s| s.s.graphics.vehicle_hd_count as f64,
            |s, v| s.s.graphics.vehicle_hd_count = v.round() as u32,
        ),
    ));
    let shifts: Vec<u32> = graphics::DECORATION_SHIFTS.collect();
    let labels: Vec<String> = shifts.iter().map(|n| shift_label(*n)).collect();
    rows.push(setting(
        "decoration-row",
        "Decoration resolution",
        "Decal and prop texture resolution. Negligible GPU cost; lowering saves minor VRAM.",
        segmented(
            "decoration",
            "Decoration resolution",
            252.0,
            &labels,
            shifts
                .iter()
                .position(|n| *n == g.decoration_resolution_shift),
            true,
            |s: &mut App, i: usize| {
                if let Some(n) = graphics::DECORATION_SHIFTS.into_iter().nth(i) {
                    s.s.graphics.decoration_resolution_shift = n;
                }
            },
        ),
    ));
    rows.push(setting(
        "af-row",
        "Anisotropic filtering",
        "Essentially free (<0.3 ms) and sharply improves roads and angled surfaces. Keep at 16x.",
        enum_select(
            l,
            layer,
            s,
            "anisotropic-filtering",
            "Anisotropic filtering",
            200.0,
            &AnisotropicFiltering::ALL,
            |a| a.label().to_owned(),
            g.anisotropic_filtering,
            true,
            |s, a| s.s.graphics.anisotropic_filtering = a,
        ),
    ));
    rows.push(setting(
        "mip-bias-row",
        "Texture mip bias",
        "Negative sharpens, positive blurs. Zero FPS impact.",
        slider(
            "mip-bias",
            "Texture mip bias",
            span(&graphics::MIP_BIAS, 0.25),
            g.manual_mip_bias,
            format!("{:.2}", g.manual_mip_bias),
            true,
            |s| s.s.graphics.manual_mip_bias,
            |s, v| s.s.graphics.manual_mip_bias = (v * 100.0).round() / 100.0,
        ),
    ));
    section(l, "detail", "Detail", None, rows)
}

fn effects(s: &App, l: &Look, layer: &mut Vec<El>) -> El {
    let g = &s.s.graphics;
    let rows = vec![
        toggle_row(
            "water-ssr",
            "Screen-space water reflections",
            "Low GPU impact (~0.2 ms); turning off softens distant water reflections.",
            g.water_reflection_ssr,
            |s| s.s.graphics.water_reflection_ssr = !s.s.graphics.water_reflection_ssr,
        ),
        setting(
            "water-res-row",
            "Water reflection resolution",
            "Negligible GPU cost on RTX 50-series; 256 x 128 saves minor VRAM.",
            enum_select(
                l,
                layer,
                s,
                "water-res",
                "Water reflection resolution",
                200.0,
                &WaterReflectionRes::ALL,
                |r| r.label(),
                g.water_reflection_res,
                true,
                |s, r| s.s.graphics.water_reflection_res = r,
            ),
        ),
        toggle_row(
            "volumetrics",
            "Unclamped volumetrics resolution",
            "Higher-res fog and clouds. Negligible GPU cost on RTX 50-series.",
            g.volumetrics_raymarch_resolution_unclamped,
            |s| {
                s.s.graphics.volumetrics_raymarch_resolution_unclamped =
                    !s.s.graphics.volumetrics_raymarch_resolution_unclamped
            },
        ),
        toggle_row(
            "motion-blur",
            "Motion blur",
            "Per-object camera blur. Negligible FPS impact; preference only.",
            g.motion_blur,
            |s| s.s.graphics.motion_blur = !s.s.graphics.motion_blur,
        ),
        toggle_row(
            "map-msaa",
            "Map anti-aliasing (MSAA)",
            "Smooths pause-map edges. Zero gameplay FPS impact.",
            g.map_msaa,
            |s| s.s.graphics.map_msaa = !s.s.graphics.map_msaa,
        ),
    ];
    section(l, "effects", "Water & effects", None, rows)
}

/// Whether the launcher writes the switches into the game's file.
fn game_file(s: &App, l: &Look) -> El {
    let mut rows = vec![toggle_row(
        "apply-settings",
        "Apply graphics settings to settings.xml on launch",
        "Keeps any other settings already in settings.xml.",
        s.s.apply_game_settings,
        |s| s.s.apply_game_settings = !s.s.apply_game_settings,
    )];
    if let Some(file) = &s.facts.settings_xml {
        rows.push(widgets::block(
            "settings-xml-row",
            path_line("settings-xml", file.clone()),
        ));
    }
    section(l, "game-file", "Game settings file", None, rows)
}
