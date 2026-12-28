# nwn-bake

Pictures and plain data from **Neverwinter Nights: Enhanced Edition**, for websites and tools:

- **Area pictures**: an area drawn from its own files (`.are`, `.git`, the tileset and its tile models) from the four corners at 30
  degrees and straight down, with a documented manifest that maps game coordinates to pixels. A whole module renders in one batch,
  and a cache keeps it current: after a module or hak change, only the areas that changed are drawn again.
- **Characters as parts**: what a character is made of (base model, head, armour, weapons, cloak, wings, with their PLT colours),
  and each part's meshes as a small file, so a web viewer can put the character together, recolour it and swap parts.
- **Areas in 3D**: an area as one glTF binary (`.glb`) for a web page, each model stored once, the tiles instanced, the doors and
  placeables as named nodes, and the textures as WebP files shared by every area.
- **Pictures** of creatures, items and placeables, and a placeable's textures.
- **Scenes**: several placeables, models, creatures and items in one picture at a free camera (perspective or orthographic),
  with lines, axis markers and points projected to pixels: two models side by side, a chess board, a lineup.
- **Flattened models**: a model at rest as triangles grouped by texture, with its walkmesh footprint; textures as PNG.

It is a command, `nwn-bake` (`nwn-bake-cli/`), and the Rust library it is built on (`nwn-bake/`), for builders and admins of
NWN:EE modules and for anyone writing a website or tool that shows them.

The handbook is at <https://baker.layonara.com/>; try the app in your browser at <https://baker.layonara.com/try/>.

## You need

- **The game:** a legally obtained installation of Neverwinter Nights: Enhanced Edition, and your module and haks. nwn-bake contains
  and ships **none** of the game's content: no models, textures, areas or other game files are in this repository or its releases,
  and its tests run on a small made-up game world they write themselves. You can try it on that world without the game (below).
- **A GPU, only for characters:** areas are drawn on the CPU and need no GPU. Characters and the pictures of creatures, items and
  placeables use wgpu, for which a software adapter is enough: Mesa lavapipe, as in Ubuntu 22.04, Debian 12 and newer. The one
  in Ubuntu 20.04 and Debian 11 (Mesa 21.2 and older) is too old.
- **To build it yourself:** Rust 1.98 or newer, a C and C++ compiler (libwebp is C, glslang is C++) and git. A first release build
  takes about 10 minutes on 4 cores.

nwn-bake is not affiliated with or endorsed by Beamdog or Wizards of the Coast. Neverwinter Nights is a trademark of its owners.

## Install

Download a binary for Linux (x86-64, glibc 2.28 or newer: Debian 10, Ubuntu 20.04 and later), Windows (x86-64) or macOS (one
universal binary for Apple silicon and Intel) from the [releases page](https://github.com/plenarius/nwn-bake/releases), and check
it against `SHA256SUMS`.

- **macOS:** the binary is signed with a Developer ID and notarized by Apple, from 0.7.1. macOS stops an
  older, unsigned one the first time; clear the quarantine flag: `xattr -d com.apple.quarantine ./nwn-bake`.
- **Windows:** the binary is Authenticode-signed, from 0.7.1. SmartScreen may warn about an older,
  unsigned one (unknown publisher): "More info", then "Run anyway".

Or build it (Rust 1.98 or newer, a C and C++ compiler, git; about 10 minutes the first time):

```sh
cargo build --release -p nwn-bake-cli      # target/release/nwn-bake
scripts/build-debian.sh                    # a Linux binary for glibc 2.28 and newer, built in Docker
```

### Install the app

NWN Bake, the app (below), has an installer on the same [releases page](https://github.com/plenarius/nwn-bake/releases), from
0.9.2:

- **Windows:** `nwn-bake-app-<version>-windows-x86_64-setup.exe` installs it for you alone, with no administrator.
- **macOS 11 and newer:** open `nwn-bake-app-<version>-macos-universal.dmg` and drag NWN Bake to Applications.
- **Linux:** the `.AppImage` (make it executable and start it), or the `.deb` for Debian 12, Ubuntu 22.04 and newer
  (`sudo apt install ./nwn-bake-app_<version>_amd64.deb`).

The installers are signed as the command is. The app updates itself: when a newer release is out, the bar at the top offers it,
shows what is new and asks before it downloads, checks and installs it. An app installed from the `.deb` says to install the new
`.deb` instead.

## Try it without the game

The source has a small made-up game world, the tests' fixture: a tileset, a module of six areas, a hak and a talk table. From a
checkout of this repository, write it to a folder, then draw two of its areas (the first command prints one that draws all six;
use `target/release/nwn-bake` if you built nwn-bake yourself):

```sh
cargo run --release -p nwn-bake --example fixture -- /tmp/nwn-bake-try
nwn-bake area-iso /tmp/nwn-bake-try/fx.mod fx_main fx_mark --view all,top --out /tmp/nwn-bake-try/out \
  --root /tmp/nwn-bake-try/game --user /tmp/nwn-bake-try/user
```

`/tmp/nwn-bake-try/out` then has five WebP pictures and a manifest per area (`fx_main.json`, `fx_mark.json`).

## Finding the game

Every command needs the game. The options below are options of each command, so they go after its name
(`nwn-bake area-iso --root <install> <module>`), not before it.

- `--root <install>`: the NWN:EE install, the folder with `data/` and `lang/`. Without it, the install is found as the game finds
  it (`NWN_ROOT`, then the usual places).
- `--user <folder>`, else `NWN_BAKE_USER`, else `NWN_HOME`: the user folder (`hak/`, `tlk/`, `override/`), the same rule for
  every command. For areas it is optional (without one, the game's default user folder).
- Haks: areas use their module's hak list, in its order (the first listed wins, as in the game), each found in the user folder's
  `hak/`, then the install's `data/hk/`. `--haks a,b,c` gives another list. The character commands use every `.hak` in `hak/`, by
  name (none when there is no `hak/`), or a module's list with `--module <module>`.
- `--tlk <name or path>` (or `NWN_BAKE_TLK`): the custom talk table, for names: a file in the user folder's `tlk/` or `hak/`
  (`.tlk` may be left out) or a path; not finding it is an error. By default the module's (none when it is not there), or the
  one `.tlk` in the user folder's `tlk/` or `hak/`.
- The install's language: English when it has `lang/en`, else the language it has (a French or German install).
- `nwn-bake --help` lists the commands, `nwn-bake <command> --help` their options. Exit codes: 0 done, 1 an error, 2 misuse
  (found before the game is opened), 3 a batch in which an area failed. `NWN_BAKE_SOFTWARE=1` uses Mesa lavapipe even when there
  is a GPU.

A **module** can be given as a `.mod`, a folder of binary files (`.are`, `.git`, `module.ifo`, ...), a folder of `nwn_gff` JSON
files, a [nasher](https://github.com/squattingmonk/nasher) project, or one area file (`x.are` or `x.are.json`, with its `.git`
beside it and the nearest `module.ifo` above it for the haks): the cheap way to draw one area of a large project.

## Area pictures: `area-iso`

```text
nwn-bake area-iso <module> <area>... --out <dir> [options]
nwn-bake area-iso <module> --all --out <dir> [--jobs N] [--cache <dir>] [options]
```

For each area, one picture per view and a manifest, `<area>.json` (`docs/area-iso.md`): the area's size and kind, the inputs'
digests and the cache keys, the options, and for each view its size and `matrix`, which maps a game point (x, y, z in metres) to a
pixel. With `--all`, every area of the module, into `webp/<view>/<area>.webp` and `json/<area>.json`, plus `manifest.jsonl` (one
line per area and view) and `index.json`.

| Option | Default | |
|---|---|---|
| `--view` (or `--views`) `sw\|se\|ne\|nw\|top\|all`, or a list (`sw,top`) | `sw` | From a corner, 30 degrees up, or straight down (north up). `all` is the four corners |
| `--scale <pixels a metre>` | 8 | |
| `--supersample 1..4` | 2 | Supersampling |
| `--format webp\|png` | `webp` | WebP: lossy, quality 85, alpha kept |
| `--background transparent\|#rrggbb` | `transparent` | |
| `--light day\|area` | `day` | Plain daylight, or the area's own sun colours |
| `--shadows on\|off` | `on` | |
| `--sun game\|X,Y,Z` | from the camera's side | Towards the sun in game axes, the same in every view; `game` is the game's own (shadows fall south-west) ([Views](docs/area-iso.md#views)) |
| `--shadow-length <factor>` | 1 | Shadows this many times as long as the light casts them, the same way round (`0.5`: half as long) |
| `--roof auto\|keep\|<metres>\|ground:<metres>` | `auto` | Interiors and underground areas are cut open over their floor; `keep` never cuts; metres cut every area at one height over its floor; `ground:2` cuts what is more than 2 m over the ground under it, so raised ground keeps its ground ([Following the ground](docs/area-iso.md#following-the-ground)) |
| `--exposure auto\|off` | `auto` | Dark areas lifted |
| `--objects on\|off` | `on` | Placeables and doors |
| `--depth` | | Also a 16-bit height picture per view |
| `--region X0,Y0,X1,Y1` | | Only this rectangle of the ground (game metres, any two opposite corners) and what stands on it, clamped to the area. One area only |
| `--mark X,Y[,#rrggbb]` | magenta | A ring 1.5 m in radius on the ground at this game point, over everything, in every view; repeatable. One area only |
| `--layout flat\|tree` | `tree` with `--all` | Files side by side, or in folders by kind and view |
| `--name '{area}.{view}.{ext}'` | | File names, for `flat` |
| `--jobs N` | half the cores (`NWN_BAKE_JOBS`) | Threads |
| `--cache-mb <MiB>` | 4096 (`NWN_BAKE_CACHE_MB`) | What the model and texture caches keep between areas (see Memory) |
| `--cache <dir>` | | Keep every key's pictures, so a change undone costs nothing |
| `--force` | | Draw even what the keys say is there |
| `--strict` | | A hak of the module's list that is not found fails the area |
| `--target <name>` | the target nasher packs by default | A nasher project's areas from this target: for areas the packed module leaves out |
| `--look <look.json>` | | Calibration constants (`nwn_bake::iso::Look`); written into the manifest and the keys |

An area whose pictures are already in the output folder (or the cache) for its keys is not drawn again. The quick key needs no
scene; when it changed (a hak was rebuilt), the area's scene is built (about half a second) and its exact key, which covers every
file the area reads, decides. Progress goes to stderr, one JSON line per area to stdout at the end. The exit code is 3 when an area
failed, and 2 on misuse (an unknown option, a value that does not parse).

```sh
nwn-bake area-iso mymodule.mod village --view all,top --out pictures/
nwn-bake area-iso ~/projects/mymodule --all --out pictures --cache pictures-cache --jobs 4
```

`--region` and `--mark` draw a close-up of one change: here a placeable moved from (41.2, 17.5) to (43.0, 18.1), its old place
ringed in orange and its new one in green, 30 m around it at 24 pixels a metre. Only the rectangle's triangles are drawn, so a
close-up of a large area takes a fraction of the whole area's time.

```sh
nwn-bake area-iso mymodule.mod village --region 27,3,57,33 --mark 41.2,17.5,#ff8000 --mark 43,18.1,#00e040 \
    --view sw,top --scale 24 --out closeup/
```

`--look` tries other values for the constants that set the look without a build. The file lists only the constants it changes
(the fields of `nwn_bake::iso::Look`); the rest keep their defaults:

```sh
echo '{"elevation_deg": 35.0, "exposure_target": 170.0}' > look.json
nwn-bake area-iso mymodule.mod village --look look.json --out try/
```

## Areas in 3D: `area-3d`

```text
nwn-bake area-3d <module> <area>... --out <dir> [options]
nwn-bake area-3d <module> --all --out <dir> [--jobs N] [--cache <dir>] [options]
nwn-bake area-3d <area.are | area.are.json | area.git | area.git.json> --out <dir> [options]
nwn-bake area-3d <module> [<template>] --draft <draft.json | -> --out <dir> [options]
```

For each area, `<area>.glb` (glTF 2.0 with `EXT_mesh_gpu_instancing` and `EXT_texture_webp`, Y up) and a manifest, `<area>.json`
(`docs/area-3d.md`): the area, the counts, the bounds, the textures it uses and every door of the `.git` with its position, bearing
and the direction its street side faces. The textures go into one folder for every area (`--tex-dir`, default `<out>/tex`), named
by their content, so areas share them and a browser can cache them for good. It is built from the same scene as the area pictures.
Beside them, `<area>.floor`: the walkable floor of the tiles' walkmeshes every 0.625 m, with its height and where the `.git`'s
placeables block it, for checks such as "is this spot on the floor" without the game.

| Option | Default | |
|---|---|---|
| `--tex-dir <dir>` | `<out>/tex` | Where the textures go |
| `--tex-uri <prefix>` | `--tex-dir` relative to `--out` | What the `.glb` puts before a texture's file name (a relative path or a URL) |
| `--max-tex <pixels>` | 512 | The first mip level no wider or higher than this |
| `--quality <0..100>` | 70 | WebP quality |
| `--objects on\|off` | `on` | Placeables and doors |
| `--draft <file \| ->` | | Bake a layout that is not a file yet, a tile painter's draft, on the area named as its template (`docs/area-3d.md`, "Drafts") |
| `--jobs N`, `--cache <dir>`, `--force`, `--strict`, `--target <name>` | | As for `area-iso` |

An area whose `.glb`, floor file, manifest and textures are already there for its key is not baked again. The exit code is 3 when an area failed.

## An area's scene: `area-scene`

```text
nwn-bake area-scene <module> <area> [--haks a,b,c] [--objects on|off] [--target <name>] [--root <game>] [--user <folder>]
nwn-bake area-scene <area.are | area.are.json | area.git | area.git.json> [options]
```

Builds the scene an area's pictures are drawn from (the tile models' triangles, water, placeables and doors, and the floor probe)
and says what is in it: counts, timings, the floor's statistics, where the roof would be cut, and the scene's digest (the same for
the same inputs). A summary on stderr, one JSON line on stdout. Useful to see why an area is drawn as it is, and to check that a
change leaves the scene alone.

## Two versions of a module: `compare`

```text
nwn-bake compare <A> <B> [--haks-a a,b,c] [--haks-b a,b,c] [--user-a <folder>] [--user-b <folder>] [--target <name>] [--objects on|off] [--jobs <n>] [--root <game>] [--user <folder>]
```

Pairs the areas of two versions of a module by resref (each side any form `area-iso` takes, with its own hak list and, with
`--user-a` and `--user-b`, its own user folder) and says which were added, removed, changed or left alone, and for a changed area
which rectangles of the ground differ: tiles, placeables and doors moved, added, removed or drawn differently. An area is changed
when its scene differs (`area-scene`'s digest); one whose `.are` and `.git` are the same, with the same haks on both sides, costs
no scene build. One JSON line per area on stdout
(`docs/compare.md`), a summary on stderr. Exit code 0 whatever changed; 3 when an area could not be compared.

Each line's `regions` go straight to `area-iso --region`, and a moved object's two places to `--mark`, for a before and after
close-up:

```sh
nwn-bake compare old.mod new.mod > changes.jsonl
nwn-bake area-iso new.mod town --out after --view top --region 19.4,60.2,35.3,70 --mark 24.3,65,#ff0000 --mark 30.3,65,#00ff00
```

## Several objects in one picture: `scene`

```text
nwn-bake scene <spec.json|-> <out.png|out.webp> [--frames-dir <dir>] [--items <dir>] [--strict-items] [--module <module>]
```

Placeables (by `placeables.2da` row), models, creatures (`.utc`, `.bic`, nwn_gff's `.utc.json`, or described in the spec) and
items, each with a position, facing, scale and texture replacements, at one camera: from a position, or round a target by yaw,
pitch and distance, perspective or orthographic, framed to what is drawn when left out. Lines, axis markers, the light, the sun's
shadows and the background (transparent or a colour) are in the spec too. A creature wears its blueprint's items, looked up as for
`thumb`. Prints the camera, each object's box and what it left out, and the pixel positions of the spec's `points`, as JSON. See
`docs/scene.md`.

### A character without a blueprint

A scene's `character` object is a body to wear what is being drawn, described in the spec: a race, a gender, a phenotype, a
cloak, a robe, armour parts and a horse (a tail of a mounted phenotype), in any animation. Every body part left out is the race's
first, the head included. `camera.view` puts the camera at the `front`, `back` or `side` of it. See `docs/scene.md`,
"Characters".

```sh
echo '{"objects": [{"character": {"race": "human", "phenotype": 3, "cloak": 1, "tail": 16}, "anim": "run", "t": 0.3}],
       "camera": {"view": "side", "pitch": 12}}' | nwn-bake scene - rider.png --user ~/nwn-home
```

### Turntables

A spec's `turntable` turns the camera round its target over a number of frames, each object's animation playing with them if
asked, and writes an animated WebP (`--frames-dir` keeps each frame as a PNG). The scene is built once and only the camera moves:
36 frames take about twice one picture's time. See `docs/scene.md`, "Turntables".

```sh
echo '{"objects": [{"character": {"race": "elf", "cloak": 1}, "anim": "walk"}], "camera": {"view": "front", "pitch": 12},
       "turntable": {"frames": 36, "delay": 80, "animate": true}}' | nwn-bake scene - walk.webp --frames-dir walk
```

## A baker that stays: `serve`

```text
nwn-bake serve [--root <install>] [--user <folder>] [--tlk <name>] [--module <module>] [--cache-mb <MiB>]
```

One JSON request a line on stdin, one answer a line on stdout: characters as parts, pictures of creatures, items and placeables, a
placeable's textures, scenes (`scene`), and areas (`area_iso`, `area_iso_key`). The game is opened once. `--cache-mb` (or
`NWN_BAKE_CACHE_MB`) bounds what it keeps for the whole process (see Memory). See `docs/serve.md`.

## The app: NWN Bake

NWN Bake (`app/`) is the library in a window of its own, for builders who keep a module open while they work
(`docs/DESIGN-app.md`). Install it (above), or build it and run it:

```text
cargo run --release -p nwn-bake-app [-- <module>]
```

- **Open a module:** a `.mod`, a folder, a nasher project or one area file, and the recent ones. The game is found as the
  command finds it; when it isn't, the app asks for its folder and keeps it in `settings.json` in its config folder. The module's
  haks in load order (those not found in red), its talk table, and its areas with their size, tileset and kind.
- **Atlas:** every area's picture in a grid, drawn in the background into the app's cache folder with the same keys as
  `area-iso --cache`, so a second opening draws only what changed. Only the rows on screen exist in the page. Sort and filter by
  name, tileset, size or kind; an area that failed shows its error.
- **An area:** the four corner views and the top, zoomable (wheel, drag, double click to fit), with the look's settings (scale,
  light, shadows, roof cut including `ground:<metres>`, exposure, sun, shadow length). The game point under the pointer comes from
  the view's `matrix` and its depth picture; a click copies `X, Y, Z`. The area's doors and transition triggers are marked on
  the picture and listed, each a link to the area its `LinkedTo` tag is in.
- **3D:** the area baked as `area-3d` bakes it (a job in the queue, the textures in one folder for every module) in a three.js
  view: orbit, a walk at eye height that keeps to the `.floor` file's walkable floor, the placeables and doors on and off, and a
  cut that hides what is above a height (on for interiors, whose ceilings the `.glb` keeps). A click on a placeable or a door
  names its resref, tag, model and position; a door links to the area it leads to, in 3D or as the picture. The area screen's
  "3D" button opens it, and its "Picture" button goes back.
- **Jobs:** a bar per job, the areas that failed with their errors and a retry, cancel (the areas not yet started), the threads
  and memory (`--jobs`, `--cache-mb`) with the measurements under Memory, and for every job the `nwn-bake area-iso` (or
  `area-3d`) command that does the same.
- **Scene:** placeables, models, creatures, items and described characters on a ground plane seen from above: drag to move, the
  wheel to turn, Shift and the wheel to scale; the camera (free or at a side, perspective or orthographic), the picture's size,
  lines, axis markers and a turntable. Draw shows the picture and the `nwn-bake scene` command; the spec saves and opens as the
  JSON that command reads, so a script draws the same picture. Templates lay the objects out (a lineup, two side by side, an item
  sheet, a chess board); a batch draws the spec once for each file of a folder or row of a CSV (`"{file}"`, `"{row}"`).
- **Assets:** every `placeables.2da` row with a model, with its size, footprint, light and particles, filtered and searched, each
  with a picture drawn in the background into the cache (named by the row's art fingerprint); a row's textures, a PLT as its
  layers, "Add to scene"; the item icons and the PLT palettes. In the browser, the list without pictures.
- **Publish:** a folder of static pages, the layout `area-iso --all` writes plus `index.html` (the atlas) and a page per area with
  its views and its transitions as links. It opens from the folder (`file://`) and from any static host.

On Linux it needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev` to build it). The page (`app/ui/`) is plain JavaScript with no build step
and also loads as a static page in a browser, where it asks a Worker running nwn-bake for WebAssembly (WASI); that side waits for
the WASI build's entry point and has not been run yet.

## Other commands

| Command | |
|---|---|
| `creature <file.bic\|.utc> <out-dir> [--anim name] [--t seconds] [--items dir]` | A character as one scene (`scene.json`, `tex/*.png`) |
| `placeable <row> <out-dir> [--anim name] [--t seconds] [--tex old=new]...` | A placeables.2da row as one scene, as `creature` writes a character's (`scene.json` with `name`, `row` and `model`, `tex/`) |
| `describe <file.bic\|.utc>` | A character as a list of parts (JSON) |
| `models <file.bic\|.utc> [--items dir]` | Every model a character's parts name, what is drawn for each and where it comes from (JSON) |
| `look <file.bic\|.utc> <parts-dir>` | `describe`, and writes the parts, textures and palettes the folder does not have |
| `part <spec.json> <out>` | One part's meshes, as `look` writes them (the spec: below) |
| `thumb <file.utc> <out.png> [size [yaw]] [--items dir]` | A picture of a creature |
| `item-thumb <file.uti> <out.png> [width [height [yaw]]]` | A picture of an item |
| `placeable-thumb <row> <out.png> [width [height [yaw]]] [--tex old=new ...] [--file path ...]` | A picture of a `placeables.2da` row |
| `placeables <out.json>` | Every `placeables.2da` row with a model: origin, size and bounds, its walkmesh's footprint, particles (an emitter that draws as it stands), light, textures |
| `textures <row>` | The textures a placeable's model draws with |
| `kind <texture> <0\|1>`, `plt <texture> <out.png>`, `plain <texture> <out.png>`, `palettes <out-dir>` | Textures and PLT palettes as PNG |
| `resources <out.json>` | The names of the icons (TGA, PLT and DDS named `i...`) and weapon part models the game has, for a list of item appearances |

A creature blueprint (`.utc`) names the items it wears by resref; a character (`.bic`) carries them. `creature`, `describe`,
`look` and `thumb` look such an item up in the folder `--items` names first (`<resref>.uti` or nwn_gff's `<resref>.uti.json`,
subfolders too: a module's own items, as a nasher project keeps them), then in the user folder's override and haks, then in
the game. An item found nowhere is left off the creature, and a line on stderr names it and its slot
(`warning: equipped item not found, drawn without it: nw_ashsw001 (lefthand)`); `--strict-items` makes that an error. An item
found that the creature may not wear is left off as the game takes it off when it loads the creature (it lacks every feat the item
needs, such as a martial weapon's proficiency, or a use limitation leaves it out), with a line saying why (`warning: equipped item
not worn, drawn without it: nw_wswss001 (righthand): the game takes it off: ...`); that is never an error. These
commands, and `item-thumb`, read nwn_gff's JSON (`.utc.json`, `.uti.json`) as well as binary files.

A part whose model the game does not have for the creature's race, gender and phenotype is drawn as the game draws it: a mounted
or large phenotype's part as its `DefaultPhenoType`'s (`phenotype.2da`), a helmet as its base item's `DefaultModel`, anything
else not at all. A rider's head and body are phenotype 0's in the game's own models, so the first is no fault. For the others,
`creature`, `describe`, `look`, `thumb` and `scene` write a line on stderr (`warning: part model missing: chest (ArmorPart_Torso
75): pmd0_chest075, nothing drawn: not found`) and list the part in their answer's `missing_parts`. `models` lists every part,
drawn as asked or not:

```json
[{"slot": "head", "field": "Appearance_Head", "number": 1, "model": "pmh3_head001", "drawn": "pmh0_head001", "from": "game",
  "note": "not found; drawn as the default phenotype's (pmh0)", "default_phenotype": true}]
```

- `slot`: `skeleton`, `head`, `helmet`, `robe`, `cloak`, `wings`, `tail`, or a body part by its name in the models (`chest`,
  `shinl`, `bicepr`, ...).
- `field` and `number`: where the part's number was read, on the creature (`BodyPart_Torso`, `Wings_New`), its armour
  (`ArmorPart_Torso`) or the item (`ModelPart1`).
- `model`: the model asked for, on the creature's own skeleton (null when the 2da row names none); `drawn`: what is drawn
  (null: nothing); `from`: the hak (`name.hak`), `override` or `game` it is read from; `note`: why another model or none is drawn;
  `default_phenotype`: what is drawn is the default phenotype's part, which is not counted as missing.

The game reads `Wings_New` and `Tail_New` where a creature has them, and the legacy `Wings` and `Tail` only where it doesn't. A
legacy field that differs from the EE one is listed with nothing drawn, so a blueprint from before EE that carries both shows
which one counts. Weapons and shields are not listed: `item-thumb` names an item's models.

`part`'s spec is a pose (`anim`, `t`) and a `base` and a `part` as `describe` and `look` print them (`nwn_bake::look::PartSpec`:
`model`, `attach`, `scale`, `textures`, `env_map`, `animated`, `colored`; their `id` and `colors` are ignored). With `part` null,
the meshes are the base's own:

```json
{"anim": "pause1", "t": 0,
 "base": {"model": "pmh0", "attach": null, "scale": 1, "textures": {}, "env_map": null, "animated": false, "colored": true},
 "part": {"model": "pmh0_head001", "attach": "head_g", "scale": 1, "textures": {}, "env_map": null, "animated": false, "colored": true}}
```

## Memory

A process that opens the game keeps the models it flattened and the textures it decoded, so the next area or picture that uses
them does not read them again. `--cache-mb <MiB>` (or `NWN_BAKE_CACHE_MB`), on every command that opens the game, `serve`
included, bounds what those caches keep between uses: a quarter for models, the rest for textures, the entries used least recently
dropped first. The default is 4096 (1 GiB for models, 3 GiB for textures). `0` keeps as little as can be (the model and the
texture made last); a value that is not a whole number of MiB, 0 or more, is refused. The limit is for the whole process: `serve`
and a batch share one budget between every game they open. It never changes a picture, a `.glb` or a key: an entry dropped is
made again, the same, when it is asked for again; a smaller cache costs time, not output.

What is being drawn is not counted: each area in progress holds its scene and its pictures while it is drawn, so a batch's peak
grows with `--jobs` and with the areas' size and `--scale`. Measured on Linux with the default caches: a 32x32 area at the default
scale peaked at about 1.4 GB in one process, and a 40-thread batch of a module of 1,338 areas at 21.5 GB. On a small machine,
lower `--jobs` first, then `--cache-mb`. Memory the caches give back is reused by the process, but is not always returned to the
system at once, so the process can look bigger than what it keeps.

## Documents

- `docs/area-iso.md`: the manifest (format `nwn-bake/area-iso`, version 1), the batch layout, the keys and the cache. JSON Schemas:
  `docs/area-iso.schema.json`, `docs/area-iso-line.schema.json`.
- `docs/area-3d.md`: areas as glTF (format `nwn-bake/area-3d`, version 2): the `.glb`'s nodes and axes, the textures, the floor file,
  the manifest and the keys. JSON Schema: `docs/area-3d.schema.json`.
- `docs/scene.md`: a scene's spec and answer (`scene`, and `serve`'s `scene` request). JSON Schema: `docs/scene.schema.json`.
- `docs/compare.md`: `compare`'s lines: what is compared, how, and what a change covers. JSON Schema: `docs/compare.schema.json`.
- `docs/serve.md`: the `serve` protocol.
- `docs/testing.md`: the tests, the fixture, the pictures' version and the golden tests on a real install.
- `docs/DESIGN-app.md`: the design of NWN Bake, a desktop and browser app on the library: its screens and decisions. Its first
  version is `app/`.
- `CHANGELOG.md`, `MOONGLOW.md`.

## Development

`cargo test --workspace` needs no game: it writes a small game world of its own. With an install,
`NWN_BAKE_GAME=/path/to/nwn cargo test -p nwn-bake-cli --test golden` also draws a few areas of the game's own campaigns and
compares them with stored fingerprints. See `docs/testing.md`.

`scripts/check.sh` runs every check CI runs (formatting, clippy, rustdoc, cargo-deny, cargo-about, spelling, writing, Markdown,
links, REUSE and the secret scans, and Biome and html-validate for the app's page). `STYLE.md` is the code and documentation
standard. `scripts/app-smoke.sh` starts the app under Xvfb and saves a picture of its window;
`scripts/installer-smoke.sh` installs a release installer and starts it on the fixture, as the release workflow does.

The handbook site is `docs/` built with MkDocs (`mkdocs.yml`): `pip install -r requirements-docs.txt`, then `mkdocs serve`.
`scripts/try-page.sh site/try` adds `/try/` after `mkdocs build`.

The app builds its page (`app/ui/`) into the binary, so a page edit needs a rebuild of about 20 seconds. A debug build started
with `NWN_BAKE_APP_UI=app/ui cargo run -p nwn-bake-app` reads the page from that folder instead, and reloads the window when a
file in it changes. A file missing from the folder comes from the built-in page. Release builds ignore the variable.

A screen of the app is files of its own, so screens built side by side don't touch the same lines:

- **The page:** the screen's file in `app/ui/js/` exports `screen` (its id, title, place in the bar, stylesheets, and its own
  engine methods for the desktop and the browser; `app/ui/js/screens.js` says what each is), plus a line in `screens.js` that
  names it. The bar, the sections and the stylesheet links are made from those as the page starts.
- **The app:** the screen's module in `app/src/` holds its commands (`#[tauri::command]`, found by `app/build.rs`, which lists
  them for Tauri) and its state (a `setup` function), and `app/capabilities/<screen>.json` allows its commands to the page; the
  build stops when a command has no permission. `main.rs` gets the `mod` line, and a `setup` call if the module keeps state.

A change that users would notice gets a changelog entry as a file of its own, `changelog.d/<short-name>.md` (the branch's name
will do), holding the bullet (or bullets) it would have put under `## Unreleased` in CHANGELOG.md, in the same style, with links
to our files written from `changelog.d/` (`../docs/X.md`). Don't edit CHANGELOG.md itself: each pull request's own file means two
of them never conflict there. `scripts/changelog.sh preview` shows the files as that section, and `scripts/changelog.sh check`
(run by CI) checks them. The release's pull request runs `scripts/changelog.sh release X.Y.Z`, which folds them into the
version's section and deletes them.

## Credits

nwn-bake is built on the [Moonglow Toolset](https://github.com/jadzziaa/moonglow-toolset) by **jadzziaa** (GPL-3.0), a module
toolset for NWN:EE written in Rust, which reads every NWN format nwn-bake uses. nwn-bake uses its crates `mg-core`, `mg-resman`,
`mg-rules` (resources and the game's data), `mg-gff`, `mg-erf`, `mg-tlk`, `mg-set`, `mg-module` (file formats and modules),
`mg-mdl`, `mg-image` (models and textures), and with the `creature` feature `mg-preview` and `mg-render` (characters). Thank you.

`MOONGLOW.md` says which Moonglow revision is used and how to move to another.

The binaries also include C and C++ libraries, built from the source their crates bundle: libwebp (BSD-3-Clause; Google's
patent grant is in the source archive), glslang through Moonglow's shader compiler (BSD-3-Clause, BSD-2-Clause, MIT, Apache-2.0
and NVIDIA's licence) and zstd (BSD-3-Clause). Each release's `THIRD-PARTY-LICENSES.html` has their licence texts and those of
every Rust crate in the binary.

The app is built with [Tauri](https://tauri.app/) (MIT or Apache-2.0). Its page includes
`app/ui/vendor/browser_wasi_shim`: [browser_wasi_shim](https://github.com/bjorn3/browser_wasi_shim) 0.4.2 (npm
`@bjorn3/browser_wasi_shim`, `dist/`), MIT or Apache-2.0, which runs nwn-bake's WebAssembly in the browser.
Its 3D and characters screens include `app/ui/vendor/three`: [three.js](https://threejs.org/) r186 (npm `three` 0.186.0: `build/three.module.js`,
`build/three.core.js` and, under `addons/`, `examples/jsm/`'s `OrbitControls.js`, `GLTFLoader.js`, `BufferGeometryUtils.js` and
`SkeletonUtils.js`), MIT, the same release as the area editor's page.

## Licence

Copyright (C) 2026 plenarius

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as
published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.

This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details.

You should have received a copy of the GNU General Public License along with this program. If not, see
<https://www.gnu.org/licenses/>.

- nwn-bake's own source code is licensed under the **GNU General Public License, version 3 or (at your option) any later
  version** (`GPL-3.0-or-later`). The full text is in `LICENSE`.
- Moonglow is licensed under **GPL-3.0 only**. The `nwn-bake` binaries include Moonglow, so the **released binaries are under
  GPL-3.0** (version 3 only).
- Each release has the complete source of its binaries, every dependency included (`nwn-bake-<version>-source.tar.gz`), and the
  licences of the third-party crates (`THIRD-PARTY-LICENSES.html`).
