- **A placeable's picture takes textures and materials given as bytes**, not only names the game has: `serve`'s placeable
  `thumb` takes `files` (file name to base64 bytes) and `placeable-thumb` takes `--file PATH`, so a page can show an emblem
  before it is in any hak. **Texture swaps on a placeable's picture now follow the game:** a bitmap with a material of its own
  name changes only when swapped to a material (a plain texture there is ignored, as in game), and a swap to a material draws
  that material whole, without the old one's normal and specular maps ([serve](../docs/serve.md)).
