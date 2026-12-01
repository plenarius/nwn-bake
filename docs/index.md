# NWN Bake

Pictures, 3D areas and characters from a **Neverwinter Nights: Enhanced Edition** module, drawn from the game's own files, for
builders and for anyone making a website or tool that shows a module.

![Chapter 1's Docks drawn from the south-west by nwn-bake area-iso](assets/app/docks.webp)

It comes three ways:

- **The app, NWN Bake:** open a module and see every area as a picture, walk it in 3D, dress a character, lay out a scene and
  publish the lot as static web pages. See [screen by screen](app.md).
- **The command, `nwn-bake`:** the same work from a script or CI: `area-iso`, `area-3d`, `scene`, `compare` and more. See the
  [reference](area-iso.md) and the [README](../README.md).
- **The library, `nwn-bake`:** the Rust crate the app and the command are built on.

## Get it

- **[Download](https://github.com/plenarius/nwn-bake/releases):** installers for Windows, macOS and Linux, and the command alone.
  [Install](install.md) says which file to take.
- **[Try it in the browser](https://baker.layonara.com/try/):** the app's page with nwn-bake built for WebAssembly. Pick your
  game folder and a module; the files stay on your machine. Characters and pictures of objects need the desktop app
  ([what the browser can't do](app.md#in-a-browser)).

You need the game: NWN Bake reads its files and ships none of them. A GPU is needed only for characters and pictures of
creatures, items and placeables; areas are drawn on the CPU.
