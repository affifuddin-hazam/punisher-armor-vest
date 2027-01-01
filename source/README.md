# Source of The Punisher Armor Vest 1.0.3

- `plugin`: `SkullVest.asi`. Gives Jason the vest, dresses him in it and adds it to the item wheel.
- `setup`: `SkullVestSetup.exe`. Makes the vest's three models from the player's own `packs.rpf`.

## What is left out

Three data files are not here, because they are made from the game's own models and pictures. The code is complete without them, but it needs them to build:

| File | What it is |
|---|---|
| `plugin/art/wheel.bin`, `plugin/art/wheel-grey.bin` | The vest's two item wheel pictures: 256 x 256, BC7, 65,536 bytes each, no header |
| `setup/src/vest.recipe` | The changes that turn the game's vest into the skull vest. The format is in `setup/src/main.rs` |

## Build

Rust for Windows (MSVC). With your own files in those places, run `cargo build --release` in `plugin` or `setup`. The plugin comes out as `skull_vest.dll`: rename it to `SkullVest.asi`.
