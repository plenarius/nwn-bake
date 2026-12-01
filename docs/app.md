# The app, screen by screen

NWN Bake keeps a module open while you work. The bar at the top has a link for each screen, the module's name, the **Theme**
(System, Light or Dark, kept between runs) and **Jobs**.

The pictures show the game's own Chapter 1 module.

## Module

Open a `.mod`, a module folder, a [nasher](https://github.com/squattingmonk/nasher) project or one area file; recent modules
are listed. The screen shows the module's haks in load order (one that isn't found in red), its talk table, and its areas with
their size, tileset and kind.

![The Module screen: Chapter 1 open, with its 113 areas listed by tileset, size, kind and transitions](assets/app/module.webp)

## Atlas

Every area's picture in a grid, drawn in the background into the app's cache. A second opening draws only what changed, so a
large module opens quickly. Sort and filter by name, tileset, size or kind; an area that failed shows its error in place.

![The Atlas: Chapter 1's areas as pictures in a grid, the Peninsula and the Docks among them](assets/app/atlas.webp)

## Area

One area from the four corners and from the top, zoomable (wheel, drag, double click to fit). Change the look: scale, light,
shadows, the roof cut, exposure, the sun and the shadow length. The game point under the pointer is shown, and a click copies
`X, Y, Z` for a script or a waypoint. Doors and area transitions are marked and listed, each a link to the area it leads to.

![The Area screen: the Docks from the south-west, its doors marked, its transitions listed, and the matching nwn-bake command](assets/app/area.webp)

## Changes

Two versions of a module side by side: two `.mod` files, two commits of a nasher project, or one module before and after a hak
rebuild. It lists the areas that differ, each with a slider between the old and new picture and close-ups with every changed
spot ringed.

![The Changes screen: one area of two Chapter 1 copies changed, three placeables moved and two removed, with the slider between them](assets/app/changes.webp)

## 3D

The area in 3D: orbit it, or walk at eye height on its walkable floor. Placeables and doors go on and off, and a cut hides what
is above a height (on for interiors). A click on a placeable or a door names its resref, tag, model and position; a door links
to the area it leads to.

![The 3D screen: the Docks in 3D, orbiting, with its doors listed](assets/app/3d.webp)

## Characters

A `.bic` or `.utc` in 3D: change a part or a colour and see it at once, play its animations, and save portraits and
turntables. Equipped items that aren't found, or that the game would take off, are listed with the reason.

![The Characters screen: a Chapter 1 guard in armour, with the parts to change and the portrait buttons](assets/app/characters.webp)

## Scene

Placeables, models, creatures, items and described characters on a ground plane: drag to move, the wheel to turn, Shift and
the wheel to scale. Set the camera and the picture's size, add lines and axis markers, and draw it. Templates lay out a lineup,
two models side by side, an item sheet or a chess board; a batch draws the scene once for each file of a folder or row of a
CSV. The scene saves as the JSON that [`nwn-bake scene`](scene.md) reads, so a script draws the same picture.

![The Scene screen: the lineup template, an armoire, a bookshelf, a box and a character, laid out on the plan and drawn](assets/app/scene.webp)

## Assets

Every `placeables.2da` row with a model, with its size, footprint, light and particles, filtered and searched, each with its
picture. A row's textures, a PLT texture as its layers, and "Add to scene". The item icons and the PLT palettes.

![The Assets screen: placeables.2da rows with their pictures, sizes and whether they block](assets/app/assets.webp)

## Publish

Writes a folder of static pages: the atlas, and a page per area with its views and its transitions as links. It opens from the
folder itself and from any static host.

![A published Chapter 1: the atlas page](assets/app/publish-atlas.webp)

![A published area page: the Docks with its views and its transitions as links](assets/app/publish-area.webp)

## Jobs

Every screen's work goes through one queue: a bar per job, the areas that failed with their errors and a retry, and cancel.
Set the threads and the memory the caches keep. Each job shows the `nwn-bake` command that does the same, to copy into a
script or CI.

![The Jobs panel: the threads and caches, and the atlas job with the nwn-bake command that does the same](assets/app/jobs.webp)

## In a browser

[NWN Bake in the browser](https://baker.layonara.com/try/) is the same page, with nwn-bake built for WebAssembly in place of the
desktop engine. Drag your game folder onto the page (and your user folder, for haks), then a module, or browse for them. The
page reads the files where they are and sends nothing anywhere. The pictures it draws are kept in the browser's storage for
this site, and the Module screen has a button to clear them. Publish saves a zip to download, or writes to a folder you pick
where the browser allows it.

![NWN Bake in the browser: the place to drag the game folder](assets/app/browser.webp)

It runs on one thread, so a large module takes longer than in the app. These need the desktop app:

- **Characters**, and the pictures in **Scene** and **Assets**: they are drawn on the GPU, which the WebAssembly build has not
  got. Scene still edits and saves the scene's JSON, and Assets still lists the rows.
- **Changes**: comparing two versions needs git and two modules open at once.
