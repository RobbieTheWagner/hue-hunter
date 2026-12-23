# Release Process

hue-hunter publishes two crates to crates.io: `hue-hunter-sampler` and `tauri-plugin-hue-hunter`. Releases are managed by [release-plan](https://github.com/embroider-build/release-plan), the same way as an npm package.

## Labels decide the version

Every PR needs one of these labels:

| Label | Change | Bump |
| --- | --- | --- |
| `breaking` | Breaking change | minor (major once 1.0) |
| `enhancement` | New feature | patch (minor once 1.0) |
| `bug` | Bug fix | patch |
| `documentation`, `internal` | Docs, CI, refactors | patch |

A PR changes only the crates whose directories it touches. A release of `hue-hunter-sampler` also bumps `tauri-plugin-hue-hunter`, which depends on it. Below 1.0, Cargo treats a minor bump as breaking, so `semverIncrementAs` in each crate's `package.json` shifts each bump down one place. release-plan applies it regardless of the version, so remove it from a crate's `package.json` in the release that takes that crate to 1.0.

## Releasing

1. Merging a labeled PR to `main` opens or updates a **Prepare Release** PR. It bumps the versions, updates `CHANGELOG.md`, and copies the new versions into `Cargo.toml` and `Cargo.lock`. Then it starts CI on that PR, because a PR the workflow opens doesn't trigger CI by itself. Wait for CI before merging.
2. Merge the Prepare Release PR. `.github/workflows/publish.yml` publishes the sampler, then the plugin, to crates.io. Then it tags each released crate (for example `v0.2.0-hue-hunter-sampler`) and creates one GitHub release with the whole changelog entry, named after one of those tags.

Publishing needs a `CARGO_REGISTRY_TOKEN` repository secret with publish rights to both crates. A version already on crates.io is skipped, so a failed run can be rerun.

## Versions

Each crate's `package.json` holds its version, because that's what release-plan reads and bumps. Nothing is published to npm (`skipNpmPublish`). `scripts/sync-cargo-versions.mjs` copies the versions into the Cargo files, and CI fails if they drift. Don't edit a crate's version by hand; let release-plan do it.
