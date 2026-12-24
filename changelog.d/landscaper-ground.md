- **Area pictures draw the Landscaper's blended ground as the game does.** A tile that mixes textures was drawn with one of them,
  so the area came out as flat squares; its material's textures, score maps and repeats are now blended for every pixel. Its mist
  sheets, nearly clear in the game, were drawn solid over what is under them; pictures and `area-3d` leave them out. The
  library's `Flat` has each group's material and `SceneTexture` has `material`, `mist` and `blend`. `area-3d` still draws
  blended ground with one texture. `PICTURES_VERSION` is 2 and `GLB_VERSION` is 4, so every area is drawn again.
