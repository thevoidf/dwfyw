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
- Scripted playthrough: `cargo run --features dev -- --playtest DIR`. Walks,
  jumps, fells a tree and collects the wood, saves screenshots to DIR, and exits
  with an error if a step fails. Look at the screenshots after visual changes.
  Keep it updated as the game grows.
