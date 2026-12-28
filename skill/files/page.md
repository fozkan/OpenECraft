# Page: `pages/<id>.json`

## What it holds

The engineering content of one page, named by the page's ID: what checks, reports,
connections and cross-references read. `id`, `name` (the page name shown in the project),
`description`, `kind` (left out for a schematic page) and the page's objects: `symbols`
(placed functions with their device `tag`, symbol and position), `wires`, `texts`,
`conn_defs` (connection definitions) and more. Every object has an `id`.

What is only drawn (lines, shapes, images, dimensions) is in the page's graphics file
([graphics.md](graphics.md)). Report pages (`kind` such as `Cover` or a report) hold no
objects; the engine generates their content.

## Rules

- The file name is the page `id`; the page name is free text and can change.
- An object ID is unique in the whole project, not only on the page (`check_files` reports
  `duplicate_id`).
- A symbol joins its device by `tag`; the device's record is in `data/devices/`
  ([record.md](record.md)). A tag that exists nowhere else makes a new device.
- `tag_offset` of a symbol places its tag block by hand, or the tag a terminal or PLC point
  writes in a field (not while its tag block shows a function text); `label_place` places its
  label (terminal number, PLC address, name). `user_defined.texts` (`TAG`, `LABEL`) goes before both.
- A new page also needs its ID in the `pages` list of the index ([project.md](project.md)).
- One property per line, keys in the writer's order, values at their default left out:
  run `fmt`.

## Code

`crates/openecraft-model/src/model.rs` (`Page`), `crates/openecraft-core/src/storage/graphics.rs`
(which fields go to which file).

## Commands

- `add_page`: a new page
- `place_symbol`: place a symbol on a page
- `add_wire`: draw a wire
- `add_text`: place a text
- `move_items`: move objects
- `delete_items`: delete objects
- `show_file`: the file with the name of every ID in it
- `check_files`: problems of the files with file and line
