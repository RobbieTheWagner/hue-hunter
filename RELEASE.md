# Release Process

hue-hunter publishes two crates to crates.io: `hue-hunter-sampler` and `tauri-plugin-hue-hunter`.

1. Bump `version` in `rust-sampler/Cargo.toml` and `tauri-plugin/Cargo.toml`. If the sampler changed, also bump the plugin's `hue-hunter-sampler` dependency to match.
2. Add the release to `CHANGELOG.md`.
3. Run `pnpm build` and commit any change to `tauri-plugin/magnifier/`. CI fails if the built page is out of date.
4. Merge to `main`, then tag it: `git tag v<plugin version> && git push --tags`.

The tag runs `.github/workflows/release.yml`, which publishes the sampler and then the plugin. It needs a `CARGO_REGISTRY_TOKEN` repository secret with publish rights to both crates.
