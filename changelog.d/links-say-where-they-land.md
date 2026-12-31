- **A transition says where it lands.** `module_info`'s links have `n`, `to_kind`, `lands` (the door or waypoint they lead to, and where it
  is) and, when several areas have the tag, `also`. Before, the first area with the tag was taken without a word, and a trigger's tag
  counted as a destination, which the game never goes to by a transition. `to_area` now prefers a tag with the same capitals and
  the kind the link says. In the library, `module_info::join` finds the destinations again for areas a caller has changed
  ([serve](../docs/serve.md)).
- **`module_info` says where the module starts and what it lists.** `start` is the module's entry area and `listed` its own list of
  areas, which can name one without files or leave one out. The library has them as `ModuleSource::start` and `ModuleSource::listed`.
  An `Info` reads back from its JSON.
