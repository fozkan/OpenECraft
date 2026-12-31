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
- A symbol joins its device by `tag`: the ID of the device (`{"id": 283}`), whose name is in
  `names` of the index ([project.md](project.md)) and whose record is in `data/devices/`
  ([record-group.md](record-group.md)). A tag written as text (`"-K1"`) that no device has
  makes a new device.
- `tag_offset` of a symbol places its tag block by hand, or the tag a terminal or PLC point
  writes in a field (not while its tag block shows a function text); `label_place` places its
  label (terminal number, PLC address, name). `user_defined.texts` (`TAG`, `LABEL`) goes before both.
- A new page also needs its ID in the `pages` list of the index ([project.md](project.md)).
- One property per line, keys in the writer's order, values at their default left out:
  run `fmt`.

## Example

`pages/9.json` of the example `cabinet_lineup`:

```json
{
  "id": 9,
  "name": "1.2",
  "description": "Single-line diagram",
  "section": 2,
  "kind": "Overview",
  "symbols": [
    {
      "id": 12,
      "tag": {
        "id": 283
      },
      "sym": "sl_mps",
      "pos": {"x": 100, "y": 84},
      "function_text": "Pump 1",
      "pins": [
        "",
        ""
      ]
    },
    {
      "id": 14,
      "tag": {
        "id": 284
      },
      "sym": "sl_contactor",
      "pos": {"x": 100, "y": 116},
      "pins": [
        "",
        ""
      ]
    },
    {
      "id": 16,
      "tag": {
        "id": 287
      },
      "sym": "sl_motor",
      "pos": {"x": 100, "y": 148},
      "pins": [
        ""
      ]
    },
    {
      "id": 18,
      "tag": {
        "id": 288
      },
      "sym": "sl_cb",
      "pos": {"x": 200, "y": 84},
      "function_text": "Pump 2",
      "pins": [
        "",
        ""
      ]
    },
    {
      "id": 20,
      "tag": {
        "id": 294
      },
      "sym": "sl_motor",
      "pos": {"x": 200, "y": 148},
      "pins": [
        ""
      ]
    }
  ],
  "wires": [
    {
      "id": 10,
      "a": {"x": 80, "y": 60},
      "b": {"x": 260, "y": 60}
    },
    {
      "id": 13,
      "a": {"x": 100, "y": 60},
      "b": {"x": 100, "y": 76}
    },
    {
      "id": 15,
      "a": {"x": 100, "y": 92},
      "b": {"x": 100, "y": 108}
    },
    {
      "id": 17,
      "a": {"x": 100, "y": 124},
      "b": {"x": 100, "y": 140}
    },
    {
      "id": 19,
      "a": {"x": 200, "y": 60},
      "b": {"x": 200, "y": 76}
    },
    {
      "id": 21,
      "a": {"x": 200, "y": 92},
      "b": {"x": 200, "y": 108}
    },
    {
      "id": 22,
      "a": {"x": 200, "y": 128},
      "b": {"x": 200, "y": 140}
    }
  ],
  "texts": [
    {
      "id": 11,
      "pos": {"x": 80, "y": 54},
      "text": "3/N/PE AC 400 V 50 Hz",
      "size": 2.5
    },
    {
      "id": 23,
      "pos": {"x": 196, "y": 119},
      "text": "=P2+CAB1-T1 frequency converter",
      "size": 2.5
    }
  ]
}
```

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
