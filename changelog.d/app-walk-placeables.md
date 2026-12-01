- **NWN Bake, 3D: walking no longer passes through thin placeables or diagonal walls.** A step on a slow frame could jump a
  placeable one sample (0.625 m) thick, and a diagonal step could slip between two blocked samples meeting at a corner; the way is
  now tried in short steps.
