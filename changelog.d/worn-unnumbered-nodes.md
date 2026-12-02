- **Creatures: a worn model's nodes that its skeleton lacks move as the game moves them.** The client binds an animation to a
  model's nodes by part number, parent by parent, and a node numbered −1 (a name its supermodel lacks) takes the keys of the
  animation's −1 node under the same parent. A rider's backpack or a robe's extra piece under `torso_g` takes the stock rider
  `walk`'s `Cloak_g` and rises about half a metre above the shoulders; nwn-bake now draws that.
