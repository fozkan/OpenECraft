# The project: manifest, index and embedded files

## What it holds

- `<name>.oecproj`, the manifest of a project folder: the project name, the file `format`,
  the folder `layout`, the project `id` (32 hex digits) and the ordered list of
  `standards`. Opening a project folder means opening this file.
- `project.json` (a project folder) or `project.oecp` (a split project): the index. Its
  `layout` is the version of the split files; `pages` is the order of the pages by their
  IDs (the names of their files in `pages/`); `project` holds the small project-wide settings that have no file of their own
  (project info, names, potentials, wire colours and numbering, property values).
- `files/<sha256>.<ext>`: documents and images the project embeds, named by the hash of
  their content. A record names one as `file:<name>`.

## Rules

- Never change `id`, `format` or `layout` by hand. A copied folder gets its own ID with
  `new_project_id`.
- The page order is the `pages` list; a page file without an entry there is not part of
  the project.
- An embedded file is never edited in place: a changed document is a new file with a new
  hash.
- `journal/`, `.cache/`, `.session/`, `.save/`, `output/` and `backup.oecz` are written by
  the engine and are not part of the project's text; leave them alone.

## Example

`lamp_circuit.oecproj`, the manifest of the example `lamp_circuit`:

```json
{
  "name": "First circuit",
  "format": 20261228,
  "layout": 31,
  "id": "01a2cae6-a1a5-78f3-a328-7381fca51f99",
  "standards": [
    "general"
  ]
}
```

`project.json`, its index:

```json
{
  "layout": 10,
  "library": 2,
  "pages": [
    "2",
    "3",
    "26"
  ],
  "project": {
    "format": 20261228,
    "info": {
      "id": "01a2cae6-a1a5-78f3-a328-7381fca51f99",
      "name": "First circuit",
      "description": "Push buttons and lamps\non one schematic page",
      "company": "OpenECraft",
      "creator": "OpenECraft",
      "date": "2026-10-27",
      "revision": "A",
      "properties": {
        "project.iso_text_heights": "true"
      }
    },
    "names": [
      {
        "id": 27,
        "name": "-F1"
      },
      {
        "id": 28,
        "name": "-P1"
      },
      {
        "id": 29,
        "name": "-P2"
      },
      {
        "id": 30,
        "name": "-S1"
      },
      {
        "id": 31,
        "name": "-S2"
      }
    ],
    "potentials": [
      {
        "name": "L1",
        "kind": "L",
        "voltage": "400 V AC",
        "color": "BK",
        "cross_section": "2.5 mm²",
        "description": ""
      },
      {
        "name": "L2",
        "kind": "L",
        "voltage": "400 V AC",
        "color": "BK",
        "cross_section": "2.5 mm²",
        "description": ""
      },
      {
        "name": "L3",
        "kind": "L",
        "voltage": "400 V AC",
        "color": "BK",
        "cross_section": "2.5 mm²",
        "description": ""
      },
      {
        "name": "N",
        "kind": "N",
        "voltage": "230 V AC",
        "color": "BU",
        "cross_section": "2.5 mm²",
        "description": ""
      },
      {
        "name": "PE",
        "kind": "Pe",
        "voltage": "",
        "color": "GNYE",
        "cross_section": "2.5 mm²",
        "description": ""
      },
      {
        "name": "+24V",
        "kind": "DcPlus",
        "voltage": "24 V DC",
        "color": "BU",
        "cross_section": "0.75 mm²",
        "description": ""
      },
      {
        "name": "0V",
        "kind": "DcMinus",
        "voltage": "24 V DC",
        "color": "BU",
        "cross_section": "0.75 mm²",
        "description": ""
      }
    ],
    "wire_colors": true,
    "wire_defaults": {
      "color": "BU",
      "cross_section": "0.75 mm²"
    },
    "wire_numbering": {
      "scheme": "Sequential",
      "prefix": "",
      "start": 1
    }
  }
}
```

## Code

`crates/openecraft-core/src/storage.rs` (the files and their rules),
`crates/openecraft-core/src/store/layout.rs` (the project folder).

## Commands

- `project_info`: name, pages, devices, errors and warnings
- `set_project_info`: change the project info
- `new_project_id`: give a copied folder an ID of its own
- `check_files`: problems of the files with file and line
- `fmt`: write or check the canonical form
