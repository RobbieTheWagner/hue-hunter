# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Hue Hunter is a magnifying screen color picker, shipped as the Tauri plugin `tauri-plugin-hue-hunter`. The `hue-hunter-sampler` crate reads screen pixels on each platform. The plugin runs a pick session, opens a full-screen transparent magnifier window, and streams sampled frames to it. Swach is its main user.

The repository is a Cargo workspace (`rust-sampler`, `tauri-plugin`, `example`). It also has a pnpm project that only builds and tests the magnifier page. The toolchain is pinned in `rust-toolchain.toml`.

## Commands

```bash
pnpm build              # Build renderer/ into tauri-plugin/magnifier/ (commit the output)
pnpm lint               # eslint plus tsc
pnpm test               # Vitest for the page's grid math (tests/*.test.ts)

cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p hue-hunter-example   # Opens the picker and prints the picked color
```

On Linux, building needs `libx11-dev`, `pkg-config`, `libpipewire-0.3-dev`, `libspa-0.2-dev`, `libclang-dev`, and Tauri's WebKitGTK packages.

## Architecture

1. **Sampler (`rust-sampler/`)** is a library. The `PixelSampler` trait in `types.rs` has `get_cursor_position` and `sample_grid`, and `sampler::create_sampler` picks the platform backend in `src/sampler/` (`macos.rs`, `windows.rs`, `linux.rs`, `wayland_portal.rs`). macOS, X11 and Wayland decode pixels through `frame.rs`. Both Linux backends capture one frozen frame per pick, because Linux can't exclude the magnifier window from a capture. The Linux backends are Cargo features (`x11`, and `wayland`, which implies `x11`). The plugin turns on `wayland` by default.

2. **Plugin (`tauri-plugin/src/`)**
   - `lib.rs` holds the `Builder`, the `HueHunterExt` trait, and the session. `pick` spawns one thread per pick. That thread alone registers and unregisters Escape, opens and destroys the window, and samples at 15 fps. The `Slot` stays `Active` until the thread has cleaned up, so the next pick can't start alongside it. Each pick's window has its own label (`hue-hunter-<n>`). Page input, Escape and window events carry that label and only ask the open pick to end, so ones left over from a finished pick are ignored. The magnifier opens only after the first sample succeeds, so the macOS Screen Recording prompt is not hidden behind it. Keep that ordering.
   - `magnifier.rs` opens the window, renders frames with `window.eval("window.__hueHunter?.frame(...)")`, and serves the `hue-hunter://` scheme. That scheme serves the embedded page and takes input as `/input/select`, `/input/cancel`, `/input/zoom-diameter/<n>` and `/input/zoom-density/<n>`. The plugin has no Tauri commands or permissions.
   - `lens.rs` holds the zoom state and grid math.
   - Escape is a global shortcut while the picker is open, when the app has registered `tauri-plugin-global-shortcut`. Its handler only records the cancel. On X11 it runs on global-hotkey's thread, and unregistering from there deadlocks.

3. **Page (`renderer/`)** is TypeScript and Tailwind 4, built by `vite.magnifier.config.ts` into `tauri-plugin/magnifier/` with fixed file names. The plugin embeds those files with `include_bytes!`, so the built output is committed, and CI checks that it matches the source. `bridge.ts` is the page's only link to the plugin.

## Testing

Unit tests cover the lens math, the scheme's routing and input parsing, cursor math, and frame decoding. `tauri-plugin/src/tests.rs` runs the pick lifecycle on Tauri's mock runtime with a fake sampler that the test steps one sample at a time, so races like a click during an in-flight frame happen on purpose. Under `cfg(test)` the magnifier uses a fixed size and skips the macOS window level, because the mock runtime has no monitors and no real NSWindow. CI's Linux job also runs `example/` under Xvfb and clicks the magnifier with xdotool. That checks a whole pick, from sampling to the click coming back.

## Releases

See `RELEASE.md`. A `v*` tag publishes both crates to crates.io.
