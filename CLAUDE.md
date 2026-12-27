# Project guide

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
  fails. All start from the menu. Scenarios: `gather`, `potions`
  (potions, tabs, pausing, settings), `village`, `fight` (blocking, and searching bodies), `story`, `events`, `arms`
  (arms, magic, the king, stealing), `wilds` (random places, faiths, the dead),
  `faith` (healing, hostile cults and their magic), `craft` (farming, fires, forging, sitting, sleeping), `looks` (weapons in use,
  clothes), `moves` (faces, blows in slow motion, walking), `sounds`, `doors`,
  `island` (sailing, pirates, skeletons), `hunt` (animals), `views` (scenery and frame times) and
  `graphics` (every graphics setting). Run those two alone. The others can run three at a time.
  Look at the screenshots after visual changes. Keep it updated as the game grows.
  It runs without a window, so that the user can keep using the computer. Leave
  it that way. Only add `--show` at the end if the user asks to watch; then the
  window takes the keyboard, and pictures are black while something covers it.
- Art: `blender -b --factory-startup -P art/FILE.py -- NAME...`, where FILE is
  `buildings` (models), `surfaces` (textures), `land` (`assets/land.bin`, no
  names), `people` or `beasts` (`assets/people.bin` or `beasts.bin` and their
  textures, no names; add `--preview DIR` for pictures of them). Blender is in `/Applications/Blender.app/Contents/MacOS/`.

## Rules that are easy to break
- No saves. Everything belonging to one life has the `Life` component and is
  thrown away before the next one, which gets a new seed.
- No classes. Everyone starts with nothing; a `Background` is only a story.
- Everything in `assets/` is made by the scripts in `art/`. Change those and run
  them again, never the results. Places in `art/land.py` and `src/terrain.rs`
  must match. Trees, items and sounds are made in Rust.
- People are parts from `art/people.py`, which `src/body.rs` joins into one mesh
  for each person. The order of bones and paints must match in both. How they
  move is in `src/pose.rs`: every kind of weapon has at least two blows, and
  all of them hit at `SWING_IMPACT`.
- Animals are from `art/beasts.py`, which uses the tools in `people.py`. The
  order of bones must match in `src/beast.rs`. They are `Npc`s without a `Rig`.
- The island is west of the mainland on the same map. Only pirates and
  skeletons live there (`Kind::ISLAND`, `Area::Island`), and people can't wade
  or walk to it. Animals only turn up on the mainland, and playtests switch them
  off (`Wilds::empty`).
- Unique things (`Unique`, `Spell`) are only a seed. Names and numbers are worked
  out from it, so that an `Item` stays small and can be a key.
- Every view should draw in under 16.7 ms on an M1 Pro.
- What the graphics settings change is all in `src/graphics.rs`. High is how the
  game is meant to look.
- Ignore TODO.md file
- Don't read Game.md unless i ask you to
