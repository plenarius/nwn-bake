# Install

Every release on the [releases page](https://github.com/plenarius/nwn-bake/releases) has the app's installers and the command
on its own.

## The app

Take the file for your system:

- **Windows:** `nwn-bake-app-<version>-windows-x86_64-setup.exe`. Run it; it installs NWN Bake for you alone, with no
  administrator.
- **macOS 11 and newer:** `nwn-bake-app-<version>-macos-universal.dmg`, for Apple silicon and Intel. Open it and drag NWN Bake
  to Applications.
- **Linux:** the `.AppImage` (make it executable and start it), or the `.deb` for Debian 12, Ubuntu 22.04 and newer:
  `sudo apt install ./nwn-bake-app_<version>_amd64.deb`. The app runs on WebKitGTK 4.1.

On the first start the app looks for the game where the game itself would be (`NWN_ROOT`, then the usual places). When it can't
find it, it asks for the folder and keeps the answer.

When a newer release is out, the bar at the top of the app offers it, shows what is new and asks before it installs it. An app
installed from the `.deb` says to install the new `.deb` instead.

## The command

The same page has `nwn-bake` alone, for scripts, CI and servers: Linux (x86-64, Debian 10, Ubuntu 20.04 and later), Windows
(x86-64) and macOS (one universal binary). Without a GPU, pictures of characters, items and placeables need the Mesa of Debian 12,
Ubuntu 22.04 or newer; area pictures need neither. Check it against `SHA256SUMS`. The [README](../README.md#install) has the details
for older, unsigned binaries and for building it yourself, and [Finding the game](../README.md#finding-the-game) says how the
command finds the game and your haks.

## Without installing

[NWN Bake in the browser](https://baker.layonara.com/try/) runs the app's page with nwn-bake built for WebAssembly. It opens one
module at a time on one thread, so it suits a look at a module, not a batch of a thousand areas. See
[In a browser](app.md#in-a-browser) for what it leaves out.
