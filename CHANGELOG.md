# Changelog

All notable changes to nwn-bake. Versions follow [Semantic Versioning](https://semver.org/); before 1.0, a minor version may
change the library's API. The area manifest has its own version (`docs/area-iso.md`), and the cache keys hold the pictures'
version (`PICTURES_VERSION`), which changes whenever a picture would. Changes not released yet wait in `changelog.d/`, a file
each, until the release puts them in its section.

## 0.13.0 (2026-12-31)

- **A transition says where it lands.** `module_info`'s links have `n`, `to_kind`, `lands` (the door or waypoint they lead to, and where it
  is) and, when several areas have the tag, `also`. Before, the first area with the tag was taken without a word, and a trigger's tag
  counted as a destination, which the game never goes to by a transition. `to_area` now prefers a tag with the same capitals and
  the kind the link says. In the library, `module_info::join` finds the destinations again for areas a caller has changed
  ([serve](docs/serve.md)).
- **`module_info` says where the module starts and what it lists.** `start` is the module's entry area and `listed` its own list of
  areas, which can name one without files or leave one out. The library has them as `ModuleSource::start` and `ModuleSource::listed`.
  An `Info` reads back from its JSON.
- **The Linux command runs on older systems.** It needs glibc 2.28 (Debian 10, Ubuntu 20.04 and later), where 0.12.0 needed 2.35,
  and a release fails if that rises. Without a GPU, pictures of characters, items and placeables still need the Mesa of
  Ubuntu 22.04, Debian 12 or newer; area pictures need neither. `scripts/build-debian.sh` writes `nwn-bake-linux`, no longer
  `nwn-bake-debian12` ([install](docs/install.md#the-command)).

## 0.12.0 (2026-12-26)

- **A placeable's picture takes a light.** The daylight comes from the north-east whatever the camera's turn, so a banner or sign
  whose face looks south was drawn in its own shade. `serve`'s placeable `thumb` takes `light`, as a scene's, so it can be lit
  from the camera's side; without it the picture is as before. The library's `placeable_thumbnail` has a `light` argument
  (#68, [serve](docs/serve.md)).

## 0.11.1 (2026-12-24)

- **`area-3d` shows the Landscaper's blended ground.** Each tile was drawn with one of its textures, a flat square; now each mesh of
  such ground has an image of its own, painted as the game's shader blends it, so any glTF viewer shows it
  ([area-3d](docs/area-3d.md#textures)). `GLB_VERSION` is 5: every area's 3D file is made again.
- **An area with an invisible object or an empty tile opens in 3D.** Such a model was written as a mesh without triangles, which glTF
  does not allow and three.js stops at. The object keeps its node, without a mesh.

## 0.11.0 (2026-12-24)

- **Area pictures draw the Landscaper's blended ground as the game does.** A tile that mixes textures was drawn with one of them,
  so the area came out as flat squares; its material's textures, score maps and repeats are now blended for every pixel. Its mist
  sheets, nearly clear in the game, were drawn solid over what is under them; pictures and `area-3d` leave them out. The
  library's `Flat` has each group's material and `SceneTexture` has `material`, `mist` and `blend`. `area-3d` still draws
  blended ground with one texture. `PICTURES_VERSION` is 2 and `GLB_VERSION` is 4, so every area is drawn again (#65,
  [area-iso](docs/area-iso.md)).

## 0.10.0 (2026-12-21)

- **A placeable's picture takes textures and materials given as bytes**, not only names the game has: `serve`'s placeable
  `thumb` takes `files` (file name to base64 bytes) and `placeable-thumb` takes `--file PATH`, so a page can show an emblem
  before it is in any hak. **Texture swaps on a placeable's picture now follow the game:** a bitmap with a material of its own
  name changes only when swapped to a material (a plain texture there is ignored, as in game), and a swap to a material draws
  that material whole, without the old one's normal and specular maps (#63, [serve](docs/serve.md)).

## 0.9.2 (2026-12-12)

- **`STYLE.md`: the area editor's starter normal maps may be made from the game's pictures** (#60). They hold directions only,
  none of the pictures' colours, and live only in the area editor's `src/starter_normals/`. No code changes; the binaries are as
  in 0.9.1 apart from the version.

## 0.9.1 (2026-12-07)

- **`scripts/check.sh`'s secret scan skips installed packages** (`node_modules/`): their strings aren't ours and trufflehog
  can't verify them, so a checkout with the MCP server's dependencies installed failed the scan.
- **serde_json 1.0.157**, past the advisories RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

## 0.9.0 (2026-12-02)

- **A creature's parts with no model are reported.** `thumb`, `creature`, `describe`, `look` and `scene` write a warning on stderr
  for each body part, robe, cloak, head, helmet, wings or tail whose model the game does not have for the creature's race,
  gender and phenotype, with what is drawn instead: a helmet's base item model, or nothing. A mounted rider's parts drawn as
  phenotype 0's, as the game draws them, are not warned about. Their answers list them as `missing_parts` (slot, field,
  number, model asked for, model drawn, where it comes from). Before, such a part was left out or replaced without a word. A
  legacy `Wings` or `Tail` field that the EE field overrides is listed as not read. **`models <file.bic|.utc>`** lists every
  model a character's parts name, what is drawn for each and which hak, override or the game it comes from
  ([README](README.md#other-commands)).
- **Creatures: a worn model's nodes that its skeleton lacks move as the game moves them.** The client binds an animation to a
  model's nodes by part number, parent by parent, and a node numbered −1 (a name its supermodel lacks) takes the keys of the
  animation's −1 node under the same parent. A rider's backpack or a robe's extra piece under `torso_g` takes the stock rider
  `walk`'s `Cloak_g` and rises about half a metre above the shoulders; nwn-bake now draws that.

## 0.8.0 (2026-12-01)

- **NWN Bake, Characters: the 3D view is lit as the portraits are**, with the renderer's daylight and its softened falloff. It
  was lit from the other side and about half again as bright.
- **NWN Bake, Characters: the 3D view runs particle emitters**, a weapon's flames for one, with the particle engine of Moonglow's
  renderer ported to the page (`app/ui/js/particles.js`).
- **NWN Bake, Characters: equipped items the game takes off are listed, with why** (a missing feat, a use limitation), and drawn
  without, as the game draws them. The creature list now shows the blueprint that is open, also when it was opened from the address.
- **NWN Bake: a Theme choice in the bar.** System, Light or Dark, kept between runs. Dark already followed the system, but
  WebKitGTK takes that from the GTK theme, so a light desktop never showed it.
- **A screen of the app is files of its own.** Each screen's page file says its place in the bar, its stylesheets and its own
  engine methods, and the bar is made from them; each screen's module in `app/src/` holds its commands, which the build finds,
  and its state, with its permissions in a file of its own in `app/capabilities/`. Changelog entries wait in `changelog.d/`, a
  file each ([README](README.md#development)). The app looks and works as before.
- **NWN Bake, 3D: walking no longer passes through thin placeables or diagonal walls.** A step on a slow frame could jump a
  placeable one sample (0.625 m) thick, and a diagonal step could slip between two blocked samples meeting at a corner; the way is
  now tried in short steps.
- **NWN Bake in the browser starts with a place to drag the game folder**, then the user folder and a module, each with a
  "browse" link. A folder chosen by browsing made Brave, Firefox and Safari ask to "upload" every file, though nothing is sent;
  dragging asks nothing.
- **A handbook site, with NWN Bake in the browser.** [baker.layonara.com](https://baker.layonara.com/) has the install steps, the
  app screen by screen and the command reference, built from `docs/`; [/try/](https://baker.layonara.com/try/) runs the app's page
  with nwn-bake for WebAssembly. A merge to main publishes both (`.github/workflows/docs.yml`).
- **The app's page from a folder, in debug builds.** `NWN_BAKE_APP_UI=<folder>` serves the page from that folder, so a page
  edit shows on a reload without a rebuild. Release builds ignore it.
- **The 3D screen's doors name the area's resref when two areas share a name.** Chapter 1's warehouse door led to "Beggar's Nest:
  Warehouse", which read as the warehouse itself; it is the other area of that name, `map_m1q5r`. A door into its own area
  says so.
- **`compare` with a user folder per side.** `--user-a` and `--user-b` open each side's game from its own user folder (its
  haks and `override/`), so one module can be compared against two hak folders; either defaults to the shared `--user`.
- **`placeables`: particles only where an emitter draws.** A row's `emitters` was true for any emitter node, so boxes, barrels
  and chests, whose splinters and flames fire only as they break, counted: 999 of the game's 1,289 rows with a model. Now it is an
  emitter that makes particles in the `default` animation the row's picture stands in (`nwn_bake::emitter_draws`): 96 rows (84
  models), exactly those whose pictures have particles. Torches lit by their `default` animation count; pictures are unchanged.
- **A creature's items it may not wear are named.** A blueprint's equipped item the game takes off as it loads the creature (it
  lacks every feat the item needs, or a use limitation leaves it out) was left off its picture in silence. It is now in
  `missing_items` with `taken_off` saying why, and `look`, `thumb`, `describe`, `creature` and `scene` warn of it
  (`equipped item not worn`); `--strict-items` does not fail on it. Pictures are unchanged: the game draws it so too.
- **NWN Bake: an area in 3D (screen 5).** The area screen's "3D" button bakes the area as `area-3d` does, as a job in the queue
  with its stages and cancel, and shows it with a vendored three.js (r186, the area editor's page's release): orbit, a walk on
  the walkable floor at eye height, placeables and doors on and off, a cut for interiors' ceilings, and a click that names a
  placeable's or a door's resref, tag and position, with a door's link to the area it leads to. The browser side asks the WASI
  build for `area_3d`.
- **NWN Bake's installers, signed, with updates.** A version tag's release also builds the app: an NSIS installer (per user) on
  Windows, one universal `.dmg` on macOS, an AppImage and a `.deb` on Linux, signed with the command's identities, each installed
  and started on the fixture in CI (`scripts/installer-smoke.sh`). The app reads `latest.json` on the newest release and offers a
  newer version in its bar, installing it only on a yes, after checking its signature. The command's archives are unchanged.
- **NWN Bake: the characters screen (desktop).** A `.bic` or `.utc` (or nwn_gff's `.utc.json`), a creature blueprint of the open
  module, or a character described as `scene`'s `character` object, in 3D from `look`'s parts with a vendored three.js. A body or
  armour part changed makes only that part's file; a colour changed is drawn at once in the page from the PLT and the palettes.
  Animations and a time slider, the equipped items not found by slot with where they were looked for, and portraits (head, bust
  or full; transparent or a colour; four lights) as PNG and turntables as animated WebP through `scene`, a turntable cut to the
  character's turning silhouette instead of the frame that fits it from every side. Particle emitters are not drawn in the 3D view.
- **Characters: the GPU adapter.** `creature::gpu()` takes only Vulkan, Metal and Direct3D 12 adapters that are WebGPU-compliant,
  a GPU before the software one (`creature::pick_adapter`). A program that also loads a webview saw Mesa's OpenGL adapter, which
  it took and wgpu then failed to validate; CI's Linux tests no longer need `NWN_BAKE_SOFTWARE=1` round it.
- **NWN Bake: the scene composer and the assets (screens 7 and 8).** Scenes are laid out on a ground plane, drawn with the
  library's `scene` and saved as its spec, so `nwn-bake scene` draws the same picture byte for byte; templates, a turntable, and a
  batch of one picture a file or a CSV row. The assets list every `placeables.2da` row with its size, footprint, light and
  particles, a picture of each drawn in the background (cancellable), its textures and PLT layers, the item icons and the
  palettes. The app now builds the library with `creature`; the browser shows the lists without pictures.
- **NWN Bake in a browser.** The app's page runs on nwn-bake for WASI in a Worker: the visitor picks the game folder (read a
  piece at a time, never copied) and a module, and the Module, Atlas, Area and Publish screens work as on the desktop, the site
  published as a zip or to a folder the visitor picks. Pictures and manifests are kept in the site's private storage (OPFS)
  across visits, shown with a button to clear them; the game files' digests are kept for the visit only (the browser gives every
  file the time 0). `scripts/pack-browser.sh` packs the page for any static host, and CI keeps it as an artifact. `serve` and
  `wasi-request` gain `module_info` (what the first screen shows, which the desktop now reads through the same library call) and
  `site` (the published pages); `wasi-request` takes an array of requests too, and `area_iso` answers its `seconds`.
- **NWN Bake: the changes screen.** Two modules, two commits of a git repository (each written into the app's cache with `git
  archive`) or one module with two hak folders, compared as a job in the queue with cancel. Changed areas first, with a slider
  between the old and new picture and close-ups of each changed region with moved objects ringed, each side drawn on its own game
  and haks; "Save comparison" makes one PNG of the close-ups side by side with a caption. `compare` now ignores rounding noise:
  an object moved by less than `--tolerance` (1 mm by default) is not a change, and an area with only such moves is unchanged,
  with `ignored` in its line. `compare::Options` takes a cancel flag.
- **The browser build: `nwn-bake wasi-request`.** One request (as `serve` takes them) a run, from a file or stdin, its answer to a
  file or stdout, for NWN Bake's page to run in a Worker on the visitor's own game folder. `scripts/build-wasm.sh` builds it for
  WASI without the `creature` feature, and CI keeps `nwn-bake.wasm`. Under WASI the game is only where `--root` says (no install
  search), and an area request's batch, its digests and its temporary names no longer need threads or a process id. The pictures,
  manifests and keys of `area_iso`, and what `area_3d` writes, are the native build's, byte for byte. Native builds are
  unchanged.
- **`scene`: turntables.** A spec's `turntable` turns the camera round its target over a number of frames (optionally playing each
  object's animation with them) and writes an animated WebP, the frames also as PNGs with `--frames-dir` (`frames_dir` in
  `serve`). The scene is built once and only the camera moves, so 36 frames take about twice one picture's time instead of 36
  times. Characters and scenes in NWN Bake need them; single pictures are unchanged.
- **`compare`: two versions of a module, area by area.** Pairs the areas of two modules (each with its own haks) and says which
  were added, removed or changed, by the scene digest, and where: the tiles, placeables and doors that differ, as rectangles ready
  for `area-iso --region` and `--mark`. Areas whose files and haks are the same cost no scene build. The library call is
  `nwn_bake::compare::compare`; the lines are in `docs/compare.md`, for NWN Bake's changes screen.
- **NWN Bake, the desktop app (first version).** `app/` is a Tauri window with the library inside it (`docs/DESIGN-app.md`): open
  a module, an atlas of every area drawn in the background into the app's cache, an area from the four corners and the top with
  the look's settings, the game point under the pointer and its transitions as links, a job queue that shows the `nwn-bake`
  command for each job, and a static site of the atlas and a page per area. The page runs in a browser too, against nwn-bake for
  WASI (not yet run there). No installers yet.
- **`scene`: a character described in the spec.** A `character` object is a race, a gender, a phenotype and what it wears (a
  cloak, a robe, armour parts and colours, a tail or a horse, wings), with no `.utc`: every body part left out is the race's first,
  the head included. Pictures of armour, cloaks and mounts needed a test creature built by hand each time, and one built with head
  0 drew every rider without a head. `camera.view` (`front`, `back`, `left`, `right`, `side`) puts the camera at a side of the
  first object, by its facing. Pictures of the other objects are unchanged.

- **Cancelling and progress inside an area, for the NWN Bake app's job queue.** `nwn_bake::control` has a cancel flag
  (`Cancel`) and a function told of each stage of each area (`Event`: scene built, placements, each view drawn, the `.glb` built,
  files written, with times), which `iso::batch::run_with` and `area3d::batch::run_with` take; `run` is unchanged. A cancelled area
  ends `cancelled`, not `failed`, and writes no picture, `.glb` or manifest. `area-iso` and `area-3d` print each stage on stderr
  when they draw one area. `serve` has an `area_3d` request, the same as `area-3d` for one or more areas. Pictures, `.glb`s,
  manifests and keys are unchanged.

## 0.7.2 (2026-11-29)

- **Builds for WASI.** The texture decoding and encoding of scenes and area bakes, and the views of `area-iso`, run in turn when
  built for WebAssembly (`wasm32-wasip1`), which has no threads: the Landscaper's browser build bakes with them. Native builds
  are unchanged.
- **A texture name past 16 characters means its first 16, as in the game.** A model's `bitmap wsf01_fieldstne44` draws
  `wsf01_fieldstne4`, with that name's material and TXI, and a name whose first 16 characters name nothing is not found. The cut
  is made where a model's names are read (`nwn_bake::texture::game_name`), so every name nwn-bake hands on is one the game has:
  `Flat`'s groups, `model_textures`, the creature and part bakes, the emitters, the area scene's texture names and what it reads
  for the keys. The Landscaper asked for `mgsd1_towerstone1` and was refused it. Pictures are unchanged; the `.glb`s name such
  materials by the cut name, so `GLB_VERSION` is 3.

## 0.7.1 (2026-11-25)

- **The release binaries are signed.** The macOS binary is signed with a Developer ID and notarized by Apple (#17), and the
  Windows binary is Authenticode-signed as ORTH DOT CA Corp (#18): macOS opens it without clearing the quarantine flag, and
  Windows names its publisher. No code changes; the binaries are as in 0.7.0 apart from the version.

## 0.7.0 (2026-11-23)

- **`area-iso --sun game|X,Y,Z`: one sun for every view, in game axes.** `game` is the direction the game lights every area from,
  towards (4000, 4500, 7000) (`nwn_bake::iso::GAME_SUN`), so shadows fall to the south-west as in the game, not east as the
  camera's light casts them in the top view. For a minimap drawn from the top view. `Look::sun` in the library and in a `--look`
  file.
- **`area-iso --shadow-length <factor>`: shorter shadows.** Shadows are drawn that many times as long, as if cast by a sun as
  much higher, the same way round, while the faces stay lit by the sun as it is: with 0.4 a 10 m tower's shadow in the game's sun
  is 3.4 m long, not 8.6 m, and a 2 m fence's still shows. `Look::shadow_length`.
- Both are fields of `nwn_bake::iso::Look`, which code that builds a `Look` without `..Look::default()` must add (hence 0.7.0).
  Their defaults draw as before: `PICTURES_VERSION`, the pictures and the keys are unchanged unless they are set.

## 0.6.1 (2026-11-19)

- **`STYLE.md`: the area editor's repositories are named `plenarius/nwn-landscaper` and `plenarius/nwn-landscaper-web`**, the
  names they are published under. No code changes; the binaries are as in 0.6.0 apart from the version.

## 0.6.0 (2026-11-19)

- **`area-iso --roof ground:<metres>`: a roof cut that follows the ground** (#13). At each point it cuts what is more than that
  many metres over the ground there, instead of one flat height for the whole area, so raised ground keeps its own floor and
  loses its own trees and roofs. The ground is the top of the tile walkmeshes; under water it is the water's surface; a small
  raised walkmesh patch (up to 12 m, `roof_ground_width` in `--look`) is taken as a building and measured from the ground around
  it. In the top view a spot the cut leaves empty shows the lowest of what was cut there. The manifest has it in `options.roof`
  (`"ground:2"`) and the new `roof_over_ground_m`; it is part of the keys. Pictures drawn without it are unchanged.

## 0.5.2 (2026-11-18)

- **`STYLE.md`: measured layout data is CC0-1.0**, described as measurements taken on a real game install rather than marked as
  Beamdog's (#10). No code changes; the binaries are as in 0.5.1 apart from the version.

## 0.5.1 (2026-11-17)

- **`deny.toml`: the four new `zip` 8.6.0 advisories** (RUSTSEC-2026-0545, -0546, -0547, -0548) are ignored, each with its
  reason: none is on a path nwn-bake or the Moonglow crates it uses can run (no `aes-crypto` or `legacy-zip` feature, no
  `extract()`, no `ZipStreamReader`). No code changes; the binaries are as in 0.5.0 apart from the version.

## 0.5.0 (2026-11-14)

- **`area-iso --region X0,Y0,X1,Y1` and `--mark X,Y[,#rrggbb]`: a close-up of one change.** `--region` draws one rectangle of the
  ground (game metres) and what stands on it, cut out of the scene as a column, so nothing outside it leaks into the picture and
  only its triangles are drawn; the shadows come from 30 m around it as well. `--mark` (repeatable) rings a game point at the
  ground's height, 1.5 m in radius, over everything, in the colour given (magenta by default). For a pull request's preview of a
  placeable moved 2 m. One area only (exit code 2 with `--all`, several areas, or a rectangle outside the area). The manifest has
  them in `options.region` and `options.marks`, and the rectangle drawn in `region_m`; they are part of the keys. Without them,
  pictures, manifests and keys are as before (`PICTURES_VERSION` stays). `serve`'s `area_iso` takes `region` and `marks`.
  Library: `iso::region` (`Region`, `Mark`, `clip`), `IsoOptions::region` and `IsoOptions::marks`, `Rendered::region`,
  `Prepared::region`, `Manifest::region_m`, `area::size_of`.

## 0.4.0 (2026-11-14)

- **`placeable`: a placeables.2da row as one scene** (`scene.json` and `tex/`, as `creature` writes a character's), for a web page that
  draws furniture in 3D: the model as a placed piece shows it (`placeable-thumb`'s), in its idle animation unless `--anim` says
  otherwise, with `--tex OLD=NEW` replacements (the furniture catalogue's styles). The scene names the row, its model and its name
  (the row's StrRef, else its label). Library: `creature::bake_placeable`; `bake_creature` and it share the scene writer, and a
  creature's `scene.json` is as before.

## 0.3.0 (2026-11-13)

- **Memory: `--cache-mb <MiB>` and `NWN_BAKE_CACHE_MB`**, on every command that opens the game, `serve` included: what the
  model and texture caches keep between uses, a quarter for models and the rest for textures (default 4096, as before: 1 GiB and
  3 GiB). `0` keeps as little as can be; anything but a whole number of MiB is refused (exit code 2 for the option, 1 for the
  variable). The limit covers the whole process: `serve`'s games, one per hak list, share it instead of each keeping the defaults.
  Pictures, `.glb`s and keys do not change (`PICTURES_VERSION` and `GLB_VERSION` stay). The README has a "Memory" section with
  measured peaks.
- Library: `game::CacheBudget` and `game::CacheLimits`, and `game::open_in` to open a game in a budget shared with other games;
  `game::open` keeps a budget of its own per game, as before. `Game::cache_budget`; `Game::set_cache_limits` now sets its budget's
  limits (shared by every game in it) and drops what is kept beyond them at once. `iso::batch::Service::cache`, the budget its
  games share.
- `deny.toml` also allows `https://github.com/plenarius/nwn-bake` as a git source, so programs that take nwn-bake from git at a
  release tag can share the file word for word.

## 0.2.0 (2026-11-12)

The first public release.

- **Area pictures** (`area-iso`): an area drawn straight from its files (the `.are`, `.git`, the tileset, its tile models and
  walkmeshes) on the CPU, from the four corners at 30 degrees and straight down. WebP (quality 85, transparent background) or PNG,
  optional 16-bit depth pictures. Interiors and underground areas are cut open over their floor; dark areas are lifted; black void
  is left out.
- **The manifest** (`nwn-bake/area-iso`, version 1, with JSON Schemas): each picture's transform from game coordinates to pixels,
  the inputs' digests and the cache keys.
- **Batches and a cache**: `--all` renders a whole module in one process on several threads; a quick key (the hak set) and an exact
  key (every file the area reads) keep the pictures current, so a module or hak change redraws only the areas it touches. A panic
  in one area's work fails that area with the panic's message and the batch goes on; a closed stderr or stdout (`| head`, `2>&-`)
  stops nothing. A picture over 16,383 pixels a side or 2^28 samples is refused before anything is allocated; an `.are` past 32
  tiles a side, or whose `Tile_List` does not match its size, fails its area.
- **Areas in 3D** (`area-3d`, `nwn-bake/area-3d` version 2, with a JSON Schema): one glTF binary per area
  (`EXT_mesh_gpu_instancing`, `EXT_texture_webp`), each model stored once and the tiles instanced, the doors and placeables as
  named nodes with their `.git` values, water, and the textures as WebP files named by their content and shared by every area.
  The manifest lists every door with the direction its street side faces. Batches, keys and a cache as for the pictures; the keys
  hold the `.glb`s' version (`GLB_VERSION`), read `development/` too, and know a hak by its SHA-256 with `--cache`, so a touched
  hak bakes nothing. The same inputs give the same files, byte for byte.
- **The walkable floor**: beside each `.glb`, `<area>.floor`, the tiles' walkmeshes sampled every 0.625 m (16 a tile): whether the
  game walks there, the floor's height in centimetres, and whether a `.git` placeable's walkmesh blocks it. For checks such as
  whether a spot is on walkable floor, its height, and which floor can be reached from a door. `placeables` (and `serve`'s
  `placeables_index`) gives each model's `bounds` and its placeable walkmesh's `footprint`.
- **Drafts** (`area-3d --draft`): a layout from a tile painter (a size, a tile list, an origin, template objects to leave out and
  tags to keep) made into an area from its template and baked as any area, with the same keys and cache: a 3D preview before the
  layout is applied. A draft of a template's own layout gives its files byte for byte, so the same `.glb` and floor file.
  `nwn_bake::area::draft`.
- **Both manifests share one shape**: the same names for the shared fields (`renderer`, `area.size_m`, `options.webp_quality`),
  every digest `sha256:` and hex, the commit always 7 characters, and only a talk table that was read recorded. The schemas'
  `$id`s are their raw files.
- **`area-scene`**: an area's scene, its floor statistics and its digest.
- **Characters as parts** (`describe`, `look`, `part`), pictures of creatures, items and placeables (`thumb`, `item-thumb`,
  `placeable-thumb`, `creature`), the placeables index, flattened models and textures as PNG.
- **`serve`**: the character, texture, placeables and area picture requests (`area_iso`, `area_iso_key`) as JSON lines over
  stdin and stdout. `textures_of` and `placeables_index` work without a GPU.
- **Modules in every form**: `.mod`, a folder of binary files, a folder of `nwn_gff` JSON files, a nasher project (read lazily,
  by its default target or by name: `ModuleSource::open_target`, `--target`), or one area file; haks in the module's order.
- **`resources`**: the names of the icons (TGA, PLT and DDS named `i...`) and weapon part models the game has, as JSON, for a
  list of item appearances.
- **The command line** (clap): `--help`, `--version`, a usage text per command. Misuse (an unknown command or option, a value
  that does not parse) exits with 2 before the game is opened; a batch in which an area failed exits with 3. The user folder is
  `--user`, else `NWN_BAKE_USER`, else `NWN_HOME`, in every command; `serve` starts without one. `area-iso`, `area-3d` and
  `area-scene` take areas the same way (a lone area file, `--all`, `--target`).
- **The game**: one way to open it (`nwn_bake::game::open`) and to resolve a texture name (`nwn_bake::texture::resolve`: an EE
  material names another image). A `--root` that is not an install says so; an install with only another language (`lang/fr`,
  `lang/de`) opens in it; haks are found whatever the case of `.hak`; a user folder without `hak/` has no haks. The custom talk
  table is the one asked for: one not found, or a file that is not a talk table, is an error; a name without `.tlk` (as a
  module's `Mod_CustomTlk` gives it) is found. Errors name the file they could not read.
- **The library prints nothing:** warnings and notes come back to the caller. A program that keeps nwn-bake loaded (`serve`, or
  a server that links the library) goes on after a failed request: locks a panic left poisoned are used as they are.
- **Release notices**: `THIRD-PARTY-LICENSES.html` has the licences of the C and C++ libraries in the binaries (libwebp with its
  patent grant, glslang, zstd) and leaves out crates only other platforms use.
- **A blueprint's equipped items**: `thumb`, `creature`, `describe`, `look` and `serve` look up the items a `.utc`
  names by resref, which they used to leave off without a word: in a folder of the module's item blueprints first (`--items`,
  `items` in `serve`; binary `.uti` or nwn_gff's `.uti.json`), then the user's override and haks, then the game. An item found
  nowhere is named with its slot: a warning on stderr, `missing_items` in `serve`'s answers and in the look; `--strict-items`
  (`strict_items`) makes it an error. Library: `nwn_bake::items`; `creature::thumbnail`, `bake_creature`, `look::describe` and
  `look::ensure` take the item lookup, and `thumbnail` returns `creature::Thumbnail`. These commands and `item-thumb` read
  nwn_gff's JSON blueprints too.
- **`keep_tags` has no default**: a draft keeps no tag from `drop_objects` unless the caller names it.
- **Scenes** (`scene`): placeables, models, creatures and items in one picture, each with a position, facing, scale and
  texture replacements, at a free camera (a position, or a target with yaw, pitch and distance; perspective or orthographic;
  framed to what is drawn when left out). Lines, axis markers, points projected to pixels, the light (`day` or an area's sun
  colours), the sun's shadows and the background (transparent or a colour). A creature wears its blueprint's items through the
  item lookup, and the items not found are named as for `thumb`. A spec file (`docs/scene.md`, `docs/scene.schema.json`), and
  `serve`'s `scene` request. Library: `nwn_bake::scene`.
- Built on Moonglow 4.0.0 (`ac17ade`).
