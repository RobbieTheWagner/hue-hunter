# Hue Hunter

> A magnifying screen color picker for Tauri apps

Hue Hunter opens a full-screen magnifier over the screen. It shows the pixels under the cursor, and the user clicks to pick one. It works on macOS, Windows, and Linux (X11 and Wayland), and samples the screen in Rust.

Hue Hunter is now a Tauri plugin. Versions up to 0.4 were an npm package for Electron, which is no longer maintained.

## Installation

```toml
# src-tauri/Cargo.toml
[dependencies]
tauri = { version = "2", features = ["macos-private-api"] }
tauri-plugin-global-shortcut = "2"
tauri-plugin-hue-hunter = "0.1"
```

The magnifier is a transparent window, which on macOS needs Tauri's private API. Turn it on in `tauri.conf.json`:

```json
{ "app": { "macOSPrivateApi": true } }
```

### Linux

Building on Linux needs the X11 and PipeWire development packages, as well as Tauri's own:

```bash
# Ubuntu/Debian
sudo apt install pkg-config libx11-dev libpipewire-0.3-dev libspa-0.2-dev libclang-dev

# Fedora
sudo dnf install pkg-config libX11-devel pipewire-devel clang-devel

# Arch Linux
sudo pacman -S pkg-config libx11 pipewire clang
```

To build without Wayland support, and without PipeWire, turn off the default features:

```toml
tauri-plugin-hue-hunter = { version = "0.1", default-features = false, features = ["x11"] }
```

## Usage

```rust
use tauri_plugin_hue_hunter::HueHunterExt;

tauri::Builder::default()
    // Lets Escape cancel the picker even when the magnifier has no keyboard focus.
    .plugin(tauri_plugin_global_shortcut::Builder::new().build())
    .plugin(tauri_plugin_hue_hunter::init())
    .setup(|app| {
        app.hue_hunter().pick(|picked| match picked {
            Ok(Some(hex)) => println!("picked {hex}"), // "#FF8040"
            Ok(None) => println!("cancelled"),
            Err(error) => eprintln!("{error}"),
        });
        Ok(())
    })
    .run(tauri::generate_context!())
    .unwrap();
```

`pick` returns at once. It calls its callback once the user picks a color, cancels, or the screen can't be sampled. While a pick is open, `pick` returns `false` and doesn't call the callback. `cancel` closes the picker without a color, and `is_picking` reports whether it is open.

The plugin needs no commands or capabilities. It serves the magnifier page itself, over a `hue-hunter://` URL scheme.

### Color names

The magnifier's label shows the hex code. To show a name too, pass a function that names a color:

```rust
tauri_plugin_hue_hunter::Builder::new()
    .color_name(|color| my_color_names::nearest(color.r, color.g, color.b))
    .build()
```

### Controls

- **Click** picks the color under the cursor.
- **Escape** cancels.
- **Scroll** changes the magnifier's size.
- **Alt + scroll** changes how many pixels it shows.

## Platform support

- **macOS** samples with Core Graphics. The first pick asks for Screen Recording permission, and the magnifier opens once it is granted.
- **Windows** samples with GDI and needs no permission.
- **Linux on X11** samples the X server directly and needs no permission.
- **Linux on Wayland** captures through the XDG Desktop Portal and PipeWire 0.3 or later. The portal asks for permission once, and its token is saved to `~/.local/share/hue-hunter/screencast-token`.

On Linux, both backends capture one still frame per pick, because Linux can't leave the magnifier out of a capture.

## Development

```
hue-hunter/
├── rust-sampler/   The hue-hunter-sampler crate, which reads the screen on each platform
├── tauri-plugin/   The tauri-plugin-hue-hunter crate
│   └── magnifier/  The built magnifier page, which the plugin embeds
├── renderer/       The magnifier page's source (TypeScript and Tailwind)
└── example/        A Tauri app that opens the picker and prints the color you click
```

```bash
pnpm install
pnpm build           # Builds the magnifier page into tauri-plugin/magnifier/
cargo run -p hue-hunter-example
```

Commit the built page with any change to `renderer/`. CI fails when it is out of date.

```bash
pnpm lint && pnpm test                 # The magnifier page
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## License

MIT © [Robbie Wagner](https://robbiethewagner.dev)

## Acknowledgments

Originally extracted from [Swach](https://swach.io), a color management tool.
