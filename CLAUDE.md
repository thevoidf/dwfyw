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
  `island` (sailing, pirates, skeletons), `hunt` (animals), `ride` (donkey, horse and dragon), `lands` (towns, lairs and the bridge of the four seasons, and the map),
  `portal` (through a portal and back, and dying there),
  `views` and `seasons` (scenery and frame times, of the middle and of the four lands),
  `sky` (frame times from the dragon), `worlds` (looks and frame times behind portals) and `graphics` (every graphics setting). Run those five alone. The others can run three at a time.
  Look at the screenshots after visual changes. Keep it updated as the game grows.
  It runs without a window, so that the user can keep using the computer. Leave
  it that way. Only add `--show` at the end if the user asks to watch; then the
  window takes the keyboard, and pictures are black while something covers it.
- Art: `blender -b --factory-startup -P art/FILE.py -- NAME...`, where FILE is
  `buildings` (models), `surfaces` (textures), `land` (`assets/land.bin`, no
  names), `people`, `beasts` or `mounts` (`assets/people.bin`, `beasts.bin` or `mounts.bin` and their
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
- Mounts (`src/mount.rs`, `art/mounts.py`) are beasts with a `Mount` and without
  an `Npc` or `Health`: nobody attacks them and they can't die. `Species::WILD`
  are the animals to hunt, `Species::MOUNTS` those to ride. The rider is `seated`
  and put into the saddle on every tick, like in the boat.
- The start area is in the middle. Around it are four lands with the same
  dangers and rewards: spring in the north-west, summer in the south-west, fall in the
  south-east and winter in the north-east. What is built there and who lives
  there is in `src/lands.rs`. They use random numbers of their own (`Rng::fork`),
  so that the middle stays the same for a given seed.
- Trees, rocks and things on the ground are `Disabled` while they are far away
  (`src/afar.rs`). Register new ones with `Afar`, and use `Allow<Disabled>` in
  queries that need all of them.
- The map among the belongings (`src/map.rs`) is painted from `land.bin` and the
  lists of houses when the game starts. A new place only needs its name there.
- The island is west of the mainland on the same map. Only pirates and
  skeletons live there (`Kind::ISLAND`, `Area::Island`), and people can't wade
  or walk to it. Animals only turn up on the mainland, and playtests switch them
  off (`Wilds::empty`).
- A portal (`src/portal.rs`) is open somewhere in the main world from the start.
  Every ten minutes it closes and another opens elsewhere. The map shows it. Behind each
  is a world (`src/realm.rs`) that a seed decides everything about. It is made on
  the way in, at `x > BEYOND`, where `terrain.rs` asks `realm.rs` instead of
  `land.bin`, and thrown away on the way out. Only the main world is hidden then,
  with `RenderLayers`. `Grade::Otherworldly` and its powers come only from the
  chest there; `Grade::roll` must never give it.
- Unique things (`Unique`, `Spell`) are only a seed. Names and numbers are worked
  out from it, so that an `Item` stays small and can be a key.
- Every view should draw in under 16.7 ms on an M1 Pro. macOS slows the graphics
  chip down in light scenes, so 15 to 18 ms can also mean that it is hardly busy.
  Compare two versions at 5120x2880, where it has to run at full speed.
- What the graphics settings change is all in `src/graphics.rs`. High is how the
  game is meant to look.
- Ignore TODO.md file
- Don't read Game.md unless i ask you to
