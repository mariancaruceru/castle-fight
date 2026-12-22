# Vendored engine crates

The `benilla-*` crates in this directory were copied from
`C:\Users\Marian\Documents\azeroth-survivors-re\crates` (upstream:
[samwhosung/benilla](https://github.com/samwhosung/benilla)) and are used under the
**MIT OR Apache-2.0** dual license, Copyright (c) 2026 Sam.

Copies of `LICENSE-MIT` and `LICENSE-APACHE` are included beside this file. Only library
sources (`src/`), manifests, and READMEs were copied; no Blizzard content, extracted MPQ
files, DBC data, screenshots, tests, or examples are included.

These crates are verbatim apart from being placed in a new workspace that supplies the
same `[workspace.package]` and `[workspace.dependencies]` values as the reference project.
They contain no game logic for Castle Fight; all gameplay, camera, UI, and fallback
assets are implemented in `crates/`.
