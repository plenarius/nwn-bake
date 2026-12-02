- **A creature's parts with no model are reported.** `thumb`, `creature`, `describe`, `look` and `scene` write a warning on stderr
  for each body part, robe, cloak, head, helmet, wings or tail whose model the game does not have for the creature's race,
  gender and phenotype, with what is drawn instead: a helmet's base item model, or nothing. A mounted rider's parts drawn as
  phenotype 0's, as the game draws them, are not warned about. Their answers list them as `missing_parts` (slot, field,
  number, model asked for, model drawn, where it comes from). Before, such a part was left out or replaced without a word. A
  legacy `Wings` or `Tail` field that the EE field overrides is listed as not read. **`models <file.bic|.utc>`** lists every
  model a character's parts name, what is drawn for each and which hak, override or the game it comes from
  ([README](../README.md#other-commands)).
