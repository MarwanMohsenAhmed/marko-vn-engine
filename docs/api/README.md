# Marko VN Engine — Crate API Reference (`docs/api/`)

Per-crate public API and function summaries generated directly from the final Phase 11 workspace source across all 15 crates, intended as a quick-reference surface for the upcoming UI editor and host shell integration.

| Crate | Public Types | Free Functions | Public Methods | Workspace Deps | Summary |
| --- | ---: | ---: | ---: | --- | --- |
| [`vn-core`](vn-core.md) | 20 | 0 | 67 | `std`-only | Deterministic core primitives and pure expression engine for the Marko VN Engine |
| [`vn-state`](vn-state.md) | 9 | 0 | 100 | `vn-core` | Unified deterministic simulation state, persistent profile, atomic rollback, and snapshot DTOs for the Marko VN Engine |
| [`vn-i18n`](vn-i18n.md) | 6 | 6 | 35 | `std`-only | Localization for the Marko VN engine: locale catalogs, Arabic plural/gender selection, BiDi-safe interpolation. No UI or media dependencies; shells shape and render the resolved text. |
| [`vn-story`](vn-story.md) | 21 | 0 | 56 | `vn-core`, `vn-state` | Deterministic, pure visual-novel story virtual machine for the Marko VN Engine |
| [`vn-save`](vn-save.md) | 16 | 13 | 25 | `vn-core`, `vn-state`, `vn-story` | Deterministic, hostile-input-safe save/load and atomic persistence for the Marko VN Engine |
| [`vn-actor`](vn-actor.md) | 18 | 0 | 34 | `vn-core`, `vn-state` | Deterministic character definitions, paper-doll appearance resolution, and bounded stats over GameState for the Marko VN Engine |
| [`vn-world`](vn-world.md) | 21 | 5 | 74 | `vn-core`, `vn-state` | Deterministic locations, navigation, schedules, quest graphs, and condition triggers over GameState for the Marko VN Engine |
| [`vn-sim`](vn-sim.md) | 35 | 0 | 60 | `vn-core`, `vn-state` | Deterministic currencies, inventory, shops, atomic transactions, and loot tables over GameState for the Marko VN Engine |
| [`vn-runtime`](vn-runtime.md) | 38 | 2 | 76 | `vn-core`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim` | Deterministic headless orchestrator for the Marko VN Engine |
| [`vn-bundle`](vn-bundle.md) | 10 | 8 | 24 | `vn-actor`, `vn-core`, `vn-i18n`, `vn-runtime`, `vn-sim`, `vn-story`, `vn-world` | Versioned, checksummed, deterministic binary content bundles (.vnbundle) and indexed asset archives (.vnpak) for the Marko VN Engine. |
| [`vn-media`](vn-media.md) | 8 | 2 | 31 | `vn-bundle` | Media assets for the Marko VN engine: image decoding to plain RGBA, asset manifest, byte-budget LRU cache for weak devices, .vnpak loading, and single-thread background decode queue. |
| [`vn-ui`](vn-ui.md) | 15 | 10 | 45 | `std`-only | Retained-tree UI for the Marko VN engine: direction-aware layout, theme tokens, plain-data draw list shells rasterise. No platform or rendering dependencies. |
| [`vn-gpu`](vn-gpu.md) | 2 | 0 | 35 | `vn-ui`, `vn-media` | Cross-platform wgpu + WGSL GPU renderer for vn-ui draw lists (Windows DX12/Vulkan, Linux Vulkan/GLES3, macOS Metal, Android Vulkan/GLES3, WebGPU). |
| [`vn-audio`](vn-audio.md) | 19 | 1 | 63 | `vn-core`, `vn-story` | Deterministic multi-channel audio mixer, voice ducking, crossfade, and pluggable backends for the Marko VN Engine |
| [`vn-tools`](vn-tools.md) | 32 | 23 | 49 | `vn-core`, `vn-i18n`, `vn-state`, `vn-story`, `vn-save`, `vn-actor`, `vn-world`, `vn-sim`, `vn-runtime`, `vn-bundle` | Deterministic headless content toolchain for the Marko VN Engine |
| **Total (15 crates)** | **270** | **70** | **774** | — | — |
