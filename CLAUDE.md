# Project guide

`Game.md` is the source of truth for this game. Re-read it before starting any
piece of work, since it changes over time. If code or a request conflicts with
it, point that out. Do not edit it unless asked.

## Stack
- Rust + Bevy (code only, no visual editor), Avian for physics.
- Versions are pinned in `Cargo.toml`. Upgrade only on purpose. Bevy's API
  changes between releases, so check the docs or source of the pinned version.
- Terrain is smooth, with individually interactive objects (trees, rocks, ore).
  It is not diggable voxels.

## Commands
- Play: `cargo run --features dev` (`dev` makes rebuilds faster)
- Unit tests: `cargo test --features dev`
- Scripted playthrough: `cargo run --features dev -- --playtest DIR SCENARIO`.
  Plays by itself, saves screenshots to DIR, and exits with an error if a step
  fails. Scenarios: `gather`, `village`, `fight`, `story`, `events`, `arms`
  (arms, magic, the king, stealing), `sounds`, `doors`, and `views` (scenery and frame
  times; run it alone). The others can run three at a time.
  Look at the screenshots after visual changes. Keep it updated as the game grows.
  It runs without a window, so that the user can keep using the computer. Leave
  it that way. Only add `--show` at the end if the user asks to watch; then the
  window takes the keyboard, and pictures are black while something covers it.
- Art: `blender -b --factory-startup -P art/FILE.py -- NAME...`, where FILE is
  `buildings` (models), `surfaces` (textures) or `land` (`assets/land.bin`, no
  names). Blender is in `/Applications/Blender.app/Contents/MacOS/`.

## Rules that are easy to break
- No saves. Everything belonging to one life has the `Life` component and is
  thrown away before the next one, which gets a new seed.
- No classes. Everyone starts with nothing; a `Background` is only a story.
- Everything in `assets/` is made by the scripts in `art/`. Change those and run
  them again, never the results. Places in `art/land.py` and `src/terrain.rs`
  must match. Trees, items, people and sounds are made in Rust.
- Every view should draw in under 16.7 ms on an M1 Pro.
