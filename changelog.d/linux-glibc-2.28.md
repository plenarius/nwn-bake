- **The Linux command runs on older systems.** It needs glibc 2.28 (Debian 10, Ubuntu 20.04 and later), where 0.12.0 needed 2.35,
  and a release fails if that rises. Without a GPU, pictures of characters, items and placeables still need the Mesa of
  Ubuntu 22.04, Debian 12 or newer; area pictures need neither. `scripts/build-debian.sh` writes `nwn-bake-linux`, no longer
  `nwn-bake-debian12` ([install](../docs/install.md#the-command)).
