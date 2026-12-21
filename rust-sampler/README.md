# Hue Hunter Pixel Sampler

A high-performance, cross-platform pixel sampling tool written in Rust for the Hue Hunter color picker.

## Overview

This library reads the pixels around the cursor on macOS, Windows and Linux. It is the sampler behind [`tauri-plugin-hue-hunter`](../tauri-plugin), which most apps should use instead.

## Platform Support

### macOS

- Captures only the grid region with `CGWindowListCreateImage` once per frame. The magnifier window sets content protection, so it is excluded from the capture.
- Reads the cursor with `CGEventGetLocation`.

### Windows

- Copies the grid region with `BitBlt` once per frame and falls back to `GetPixel` if that fails.
- Reads the cursor with `GetCursorPos` and converts between logical and physical pixels using the DPI scale.

### Linux (X11)

- Captures the root window once with `XGetImage` when sampling starts, before the magnifier window is shown, and samples every grid from that frame. Re-capturing would include the magnifier, because Linux can't exclude a window from capture. Live content under the cursor does not update during a pick.
- 32-bit visuals are copied directly. Other depths are decoded per pixel by their color masks.
- Reads the cursor with `XQueryPointer`.

### Linux (Wayland)

- Asks the XDG Desktop Portal for a monitor screencast, reads one frame over PipeWire, then samples from it the same way as X11.
- Handles the BGRx, RGBx, xRGB and xBGR families (with or without alpha) and the stream's real row stride. Other formats are reported as an error. It gives up after 5 seconds without a frame.
- The permission token is saved to `~/.local/share/hue-hunter/screencast-token`, so the dialog appears once.
- Reads the cursor through XWayland with `XQueryPointer`. Known limits: the X11 backend is tried first and also succeeds under XWayland, and XWayland only sees the pointer over X11 windows. See the open issues in the repository.

## Linux Setup

### Build Dependencies

#### For All Linux Users (X11 + Wayland)

```bash
# Ubuntu/Debian
sudo apt install build-essential pkg-config libx11-dev libpipewire-0.3-dev

# Fedora
sudo dnf install gcc pkg-config libX11-devel pipewire-devel

# Arch Linux
sudo pacman -S base-devel pkg-config libx11 pipewire
```

**Note:** PipeWire support is enabled by default. This allows the sampler to work on both X11 and Wayland systems seamlessly:

- On X11: Uses direct X11 capture (fastest)
- On Wayland: Falls back to Portal + PipeWire (with persistent permissions)

#### Optional: X11-Only Build

If you only need X11 support (no Wayland):

```bash
cargo build --no-default-features
```

The PipeWire dependencies are already included in the default build above, so Wayland support is automatically enabled.

### Runtime Dependencies

#### For X11

No additional runtime dependencies! X11 direct capture is used automatically.

#### For Wayland

PipeWire must be running (standard on modern Linux distros):

```bash
# Check if PipeWire is running
systemctl --user status pipewire

# Most modern distros (Ubuntu 22.04+, Fedora 34+, etc.) have PipeWire by default
```

**First-time Permission:**

- On first use, you'll see a system dialog asking for screen capture permission
- Click "Share" to grant permission
- The permission token is saved in `~/.local/share/hue-hunter/screencast-token`
- Future launches will use the saved token automatically (no permission dialog)

## Usage

```rust
use hue_hunter_sampler::sampler::create_sampler;

let mut sampler = create_sampler()?;
let cursor = sampler.get_cursor_position()?;
// 9 rows of 9 colors centered on the cursor.
let grid = sampler.sample_grid(cursor.x, cursor.y, 9)?;
println!("{}", grid[4][4].hex_string());
```

On Linux, turn on the `x11` feature, or `wayland`, which also turns on `x11`. Without either, `create_sampler` returns an error on Linux.

## Permissions

### macOS

- Requires "Screen Recording" permission in System Preferences → Security & Privacy → Screen Recording
- The permission belongs to the app that links this crate

### Linux (Wayland)

- Uses XDG Desktop Portal screencast permission
- Permission dialog appears on first use (before magnifier shows)
- Permission token saved to `~/.local/share/hue-hunter/screencast-token` for future use
- To revoke: Delete the token file or revoke via desktop environment settings

### Linux (X11)

- No special permissions required
- Direct X11 access for pixel sampling and cursor position

### Windows

- No special permissions required
- Uses standard GDI APIs
