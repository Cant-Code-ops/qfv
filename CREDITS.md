# Credits & Attributions

Everything below is taken from this repository: its manifests, source comments,
and licence notices. Where code was ported, the source file says so. Commit
hashes in those comments identify the exact revisions.

## Base project

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors is the base of everything here. Licensed GPL-3.0-or-later, as is
  this fork. Several upstream pull requests were ported by hand, among them
  #3635 (thread affinity, by TG0000), #2427 (parallel DirectStorage reads, by
  imjustprism), #1924 (merged geometry stages: wbkepler's #1399, rebased by
  slatefield, with molodayamama's fix), #3921 (the GPU scheduling class), and
  #1799 (indirect draws, by way of M1LK and ApexIV). Other numbered upstream
  pull requests are named in the comments of the files they touched.

## Other forks and projects whose code or ideas are used

- **`larp`** (`larpcity/larp`, GPL-3.0): mip-level texture streaming hooks and
  residency layer (`vk_tex::mips`, `mips_tex_hooks.rs`), streamed chunk and
  write-combined heap finalizers (`streamed_wcheap_hooks.rs`,
  `victory-mem/src/finals.rs`, `xmem/finals.rs`), static TLS handling
  (`victory-loader/src/tls.rs`), mouse capture and dead-zone logic
  (`gameinput/mouse.rs`), `XboxBvhBuilder` triangle decoding (`vkrt/decode.rs`),
  map-watch lock mode (`resource.rs`), and the compile progress banner layout
  (`stats_draw/banner.rs`).
- **[mothercore](https://github.com/motherforge/mothercore)** (formerly
  **Project Luna**, GPL-3.0): borderless/Alt+Enter and fit-to-monitor window
  handling (`window_mode.rs`), startup splash screen (`splash.rs`), shader
  compile banner timing (`stats_draw/banner.rs`), guard-rest fault throttling
  (`VICTORY_VK_GUARD_REST_US`, `victory-mem/src/guard`), NaN scrubbing
  (`victory-shader/src/emit/lower/nan_scrub.rs`), pure-waterfall collapse
  (`collapse.rs`), lifecycle shutdown helpers (`lifecycle.rs`), the linear
  gain-ramped `chad.dll` audio DSP convolution (`victory-hle/src/modules/dsp`).
- **[VI-Ultrawide](https://github.com/outcome/VI-Ultrawide)** by PicaroDL and its
  contributors (MIT, commit `9f5c60f`): the interface, camera, button prompt,
  loading-art and safe-zone patches for other output sizes
  (`victory-loader/src/ultrawide/ui.rs`, which holds its licence), and the
  render target heap and alias pool sizes (`victory-loader/src/output_memory.rs`).
- **[tequila](https://github.com/recompdev/tequila)** (GPL-3.0-or-later): the
  output arena's size, `backbuffer_budget_for`, and the pools a native 4K scene
  needs, `enlarge_render_pools`, both of commit `207a096`
  (`victory-loader/src/output_memory.rs`). What else was ported from it is named
  in the source files, with the commits.
- **[XCL](https://github.com/ivall/xcl)** by ivall and its contributors
  (GPL-3.0): the decoder and handler that emulate console-only CPU
  instructions (`victory-loader/src/console_insn*.rs`), ported from its
  `insn.rs` and `eh.rs`.
- **[victory-amd](https://github.com/myokex/victory-amd)** by myokex: the guard
  over every view of a memory page (commit `c6dc4d8`), which adapts pull request
  #115 here by Spexivus, its correction by joroyt, and a part of VIctory #1122 by
  tightfall; and the table-buffer idea (`c3723f3`, by way of VItoriaBr
  `8c0758dd`). Joshua Odom wrote the read-beside fix for kernel reads into guest
  memory (commit `10ea38e` of the same fork family).
- **avatarmanz/VIctory-7900XTX** by avatarmanz: the keep-awake clock helper
  (`5f86fa30`), the wide compare of bytes under shader writes (`b6202840`), the
  lock-free read-only block bits (`2aa8134b`, `74045e46`), the snapshot-pool
  size (`52e0c03f`), and the idea of a quick check before forgetting a
  descriptor slot (`a284ca74`).
- **fxceless** and **rorodev6/victory-nvidia-megafork**: 16-bit halves handling
  (`58de9bf4`, pull request #927), the panic-safe pipeline worker (`b5fc03002`),
  the one-time wait for a pipeline (`77e13a974`), a heap-pass idea (`895a23bc`),
  and several fixes whose commits and issue numbers the source names.
- **trustno1-coder/VIctory-NVIDIA**: the mimalloc allocator (pull request 11 by
  Dastano) and the normalizing of resource and view descriptions (`4eead678b`,
  `144aca0fa`), the first of which cites **JMAN730/project-flamingo**
  (`b1e0cd1d`).
- **Aspect12**'s build, which has it from **NitricAcidDev**: which render
  target the phone camera draws its photo into, and that the title encodes the
  photo from that texture's memory (`VICTORY_PHOTO_BACK`). No code was taken:
  the copy back here is `texback`'s own.
- **abilliontokens** (trustno1-coder/VIctory-NVIDIA pull request 937, head
  `812e721da`), after **anoyarou** (Marvisak/VIctory pull request 3399): the
  SWF reader and shape writer in `victory-formats` and the PlayStation prompt
  movie's rebuild in `victory-game` (`VICTORY_PROMPTS`). The prompt symbols
  are **Kenney**'s input prompts (CC0). The choice of prompts and the
  hand-over at the title's read come from **Aspect12**'s build.
- **Leslie-d-a/VIctory-NVIDIA-HWRT**, the **sandbar** fork (`hwrt-direct`), and
  **dakisback2/VIctory-Nvidia-Linux** (original author): the lifting of the
  console's ray-traversal loops to DXR ray queries, the replacement for
  `XboxBvhBuilder.dll`, and the console acceleration-structure ABI structs used
  by the Vulkan ray-tracing path. The sandbar fork's frame-time offsets also
  inform the in-game benchmark.
- **steenax** ([gitlab.com/Steenax6/victory](https://gitlab.com/Steenax6/victory),
  `ef70b7147`): the script-command table and the hook method behind the
  benchmark's clock and weather holds (`after_scripts`, `bench/title.rs`). The
  command numbers in turn come from modpapi/scripthook-vi's `nativedb`
  (CC BY 4.0).
- **Peppacodes/playablegames-peppa** (`e042b3a6`): the switch-flipping A/B
  facility (`ab.rs`).
- **maren-halv/VIctory-Fast** (`eb37550c`): the ignore mode of the thread-affinity
  module.
- **rezon** (`1641cb65`): the keep-by-list descriptor switch.
- **triippywhale** (`6e502b3b`, `d0581a55`, `cc368c7c`): skipping a copy of a
  resource onto itself, and leaving guarded view memory out of write-watch
  queries.
- **ccs03**: the texture heap design (`cf2e9bb3`, `ebda542c`, `32baa610`,
  `50066a81`).
- **foxhound** (`03ab73969`): the test and the forms for the console's float
  operations.
- **Lumen** (`b4c7769e`): the report behind the lock between tile mapping and
  texture uploads.
- **uiliannn/VItoriaBr** (`18df163`, `8c0758dd`): the level-of-detail operand
  fix, and the route by which the table-buffer idea reached this tree.
- **EngineHook** (`6bf71a63`, GPL-3.0-or-later): where to look for the title's
  faults and for its streaming budget (`title_hooks::fixes`, `vram_budget`,
  `block_arena`). It names VODKA, rinsrevenge, Kestrel Next, Darner,
  larp-more-better, leonida, sov87 and Legend as the finders of the faults. The
  code here is our own, written from the title's behaviour.
- **[PengVIn](https://git.gtahub.st/Panzanella/PengVIn)** (`868b0c8`,
  GPL-3.0-or-later): the in-place weather fixes, the rain fix, and the rain
  height range (`title_hooks/fixes/weather.rs`, `rain.rs`, `rain_range.rs`, from
  its `weather.rs`, `rain.rs` and `rainrange.rs`), and the preset
  deserialization hook design for the hardened PS5 Pro preset
  (`title_hooks/graphics_preset.rs`, from its `graphics_settings.rs`). It has
  the rain and rain-range fixes from **VODKA** v0.9.0-rc.4 (GPL-3.0-or-later).
- **[Tequila](https://github.com/recompdev/tequila)** (`be81e62`, `207a096`,
  `b6a8cb5`, GPL-3.0-or-later): when a weather lock counts as left behind, which types and
  states are the story's, the title's weather lock, and a season that only moves
  forward (`title_hooks/fixes/season.rs`, with `sov87/larp-weather-fix`), and
  findings for the hardened PS5 Pro preset (`title_hooks/graphics_preset.rs`). From
  `91c48740f2d8` and `166490047c7d`: the idea of mesh programs without the
  outputs that nothing reads (`vkpipe/meshtrim.rs`; no code of it is used).
- **[Darner](https://git.gtahub.st/lllljj1991/Darner)** (`8967721fe0c0`,
  GPL-3.0-or-later): the same idea, in its `emit/handed.rs`. No code of it is
  used.
- **[Clancy](https://github.com/ka1qux/clancy-larp)** by ka1qux (`1409975`,
  `0b26ea64f`, GPL-3.0-or-later): why a story list that was not cleared before a load must not
  move the season, and the wait for quiet play. From `6cb4853b10b2`: the order of
  the render phases (`title_hooks/phase_order.rs`, from its `phase_order.rs` and
  `hooks.rs`). From `0b26ea64f`: findings for the hardened PS5 Pro preset
  (`title_hooks/graphics_preset.rs`).
- **[Clancy](https://github.com/ka1qux/clancy-larp)** by ka1qux (`9b2007f1122a`,
  GPL-3.0-or-later) and **[Tequila](https://github.com/recompdev/tequila)**
  (`054dedc77d` by Marc Mas, GPL-3.0-or-later): the title's screenshot call
  answered with the next presented frame saved as a PNG, so the photo studio
  saves, and the result's layout and SDR format
  (`victory-hle/src/modules/display.rs`, from their `display.rs`). Written
  afresh; no code of them is used.
- **`mmc/PS5-Pro-Preset`** (`017ac15`, GPL-3.0): tier reference for the
  hardened PS5 Pro graphics preset (`title_hooks/graphics_preset.rs`).
- **VI-Patch "Weather fix"** by ZiZc3, TaPiOn-, and idarius: which season belongs
  to which chapter. No code of it is used.
- **[sov87/larp-weather-fix](https://github.com/sov87/larp-weather-fix)**
  (`4a675df`, GPL-3.0-or-later): the places in the title and the faults behind
  the weather fix, on which both of the above build.
- **[LarpCity's larp](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp)**
  (`507b0b8b`, GPL-3.0-or-later): taking a lock of the title's without waiting
  (`weather/rain.rs`), and the rain height range (`rainrange.rs`).
- **[KetcappDev/Larp-Universal-Rain-Fix](https://github.com/KetcappDev/Larp-Universal-Rain-Fix)**
  (`ec173d9`, MIT): the finding that the seasons' rain types can borrow a rainy
  sky preset. No code of it is used.
- **yuriko**: the setting behind the `release-thin` profile.
- **Aspect12**: root signatures on Windows 10 (`victory-gpu/src/root.rs`), pull
  request [#13](https://github.com/lewisdoesstuff/QFV/pull/13) of this fork.
- Pull requests merged into this fork earlier: #305 by Flyander, #648 and #670
  by Jonirulah, #747 by AscilCH, and #999 by cxy0072019-sketch, which ports a
  patch by Geckomacabre.

## Libraries and tools

Rust crates (see `Cargo.toml`, `Cargo.lock`, and
`apps/victory-launcher/Cargo.toml`): `ash` (Vulkan bindings, MIT OR Apache-2.0),
`libloading` (ISC), `windows` and `windows-sys`, `object`, `blake3`, `twox-hash`
(MIT), `zlib-rs` (Zlib), `opus-pure` (BSD-3-Clause), `mimalloc`, `memchr`,
`clap`, `serde`, `toml`, `tracing` and `tracing-subscriber`, `anyhow`,
`thiserror`, `walkdir`, `tempfile`, and `rfd` (MIT). `loom` is used for
model-checked tests in `victory-mem` only. The launcher UI uses
**[Rune](https://github.com/anomalyco/rune)** (MIT, Anomaly) and bundles the
**Geist** / **Geist Mono** fonts (SIL Open Font License 1.1; see
`apps/victory-launcher/assets/fonts/OFL.txt`), with the cursive `QFV` mark
geometry derived from **Kaushan Script** (Copyright © 2011 Pablo Impallari and
Igino Marini, SIL Open Font License 1.1).

Other software and references:

- **FFmpeg** (LGPL-2.1-or-later, used under GPL-3.0-or-later): the XMA2 frame
  decoder in `victory-formats` follows `libavcodec/wmaprodec.c`, and its tables
  are converted from `wmaprodata.h`.
- **AMD's address library (addrlib)**, as shipped in Mesa (MIT): the algorithm
  behind the console texture layouts in `victory-formats`. Mesa and LLVM also
  served as references for GFX10 format numbers and operand order, together with
  AMD's RDNA instruction-set documentation.
- **The Khronos validation layer** is an optional tool that the diagnostics
  paths can load, and the **DirectX Shader Compiler** (`dxcompiler.dll`) and
  validator (`dxil.dll`) from the Windows SDK are ones that the shader
  translator's own checks can. None ships here.
- **The BCPack tables** in `crates/victory-formats/src/bcpack-tables.bin` are
  constants of the console's texture packing format, not our work. See the
  exception in [docs/asset-policy.md](docs/asset-policy.md).

This fork's changes were developed with
[Claude Code](https://claude.com/claude-code).
