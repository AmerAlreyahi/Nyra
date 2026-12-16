# Liquid Glass in Rust GUIs (research, 2026-12-06)

Question from the owner: is there any Liquid Glass (Apple-style refracting glass) for Rust GUIs,
official or not? Short answer: no mainstream toolkit has it built in (iced 0.14 included), but
several young open-source projects do it, and one is embeddable in our renderer.

| Project | What it is | Real refraction? | Usable from iced/our wgpu? | Licence | Maturity |
|---|---|---|---|---|---|
| [al1h3n/liquid-rust](https://github.com/al1h3n/liquid-rust) | wgpu library: give it your content texture + glass shapes, it draws glass on top | Yes (Snell's law bevel, per-channel dispersion, blur pyramid) | **Yes in principle** (takes your device/queue/encoder), but needs **wgpu 30**; iced 0.14 is on wgpu 27 → port its WGSL into our own iced shader widget | MIT OR Apache-2.0 | v0.2.6, 29★, tests + CI; needs Rust 1.99 |
| [MasterKPG/rust-glass](https://github.com/MasterKPG/rust-glass) | Its own immediate-mode UI framework in the Liquid Glass style | Yes (refraction, dispersion, blur, rim light) | No (own window/framework) | MIT OR Apache-2.0 | "early", 266★, contributions closed |
| [ziuus/liquid-glass](https://github.com/ziuus/liquid-glass) | Lensing UI engine for Linux/Wayland | Claimed (Snell, Cauchy dispersion) | Unclear; wgpu 0.19 | MIT | 8★, Wayland-focused |
| [edsonayllon/liquid-glass](https://github.com/edsonayllon/liquid-glass) | Native macOS NSGlassEffectView overlay on any window | Yes (Apple's own) | Overlay on the window, not inside our drawing; iced example only planned | MIT OR Apache-2.0 | early; macOS 26+ |
| [liquid-glass-rs](https://docs.rs/liquid-glass-rs), [rio-window](https://docs.rs/crate/rio-window/0.5.14/source/src/platform_impl/macos/glass.rs) | Native macOS glass behind a window (Tauri / Rio terminal) | Yes (Apple's own) | Window background only | various | macOS 26+ |
| [1234igor/gpui-liquid-glass](https://github.com/1234igor/gpui-liquid-glass) | Live glass material for Zed's GPUI | Not stated | No (GPUI fork) | MIT | 5 commits, macOS |
| [bevy_liquid_glass_studio](https://github.com/shengyusi-SYS/bevy_liquid_glass_studio) | Liquid glass for Bevy UI | Yes | No (Bevy fork) | MIT | young |
| heonny/egui-glass | Liquid-Glass-style surfaces for egui | Yes (per search result) | No (egui) | ? | young |
| [Blinc](https://github.com/project-blinc/Blinc) | Rust UI framework with `Material::Glass` | Probably blur/tint only (unverified) | No (own framework, wgpu 26) | Apache-2.0 | 592★ |
| [Dodai dodai-iced](https://github.com/Dodai-Tech/dodai-ui) | iced 0.14 component library | No (frosted blur only) | Styling layer only | MIT | v0.1 |

## Fit for Lucidra

Only one route gives glass *inside* the app (over photos/video): port liquid-rust's MIT/Apache WGSL
shaders into a Lucidra iced shader widget on wgpu 27 (same approach as the video import, ADR 0002).
Native window materials (macOS 26 NSGlassEffectView, Windows 11 Mica/Acrylic) are a separate,
cheaper option for the window background only.

Constraints (AGENTS.md performance rule): GPU work every frame under the controls during video;
contrast over bright media; the golden renderer (tiny-skia) cannot draw it. Decision deferred to a
post-v0.1 spike; flat panels stay the default.
