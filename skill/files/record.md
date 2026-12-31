# Records: `data/<field>/…`, `data/<field>.json`, `order.json`

## What it holds

The project's data outside the pages, one rule per field of the project:

- **A map, one file per entry** (`import_sources`, `foreign_keys`): `data/<field>/<x>/<key>.json`,
  the file a JSON object with the one key of its entry. `<x>` is one of 16 folders that keep
  a folder small; the file name is a safe form of the key with a hash, so read the key from
  the file, never from its name. The rows of the devices, plugs, strips and PLC cards are in
  group files ([record-group.md](record-group.md)).
- **A list, one file per record** (`baselines` by `name`; `symbols` by `key` in a split
  project, a project folder keeps them in `library/`), with the order of the list in
  `data/<field>/order.json`.
- **One file** (`data/<field>.json`): `forms`, `layout`, `structures`, `property_db`,
  `next_id` and the other project-wide fields.

Cables and harnesses are grouped ([record-group.md](record-group.md)), parts have files of
their own ([part.md](part.md)), clients too ([client.md](client.md)).

## Rules

- A record in the wrong file (its key or ID names another) is reported by `check_files` as
  `wrong_file`.
- `order.json` lists every record of its field once; a record missing there is put at
  the end.
- `data/next_id.json` is the ID counter of client 0 only; never lower it.
- A field the engine does not know is dropped by the next save.

## Example

`data/structures.json` of the example `office_lighting`:

```json
{
  "segments": [
    {
      "id": 54,
      "aspect": 4,
      "text": "CO1",
      "description": "Corridor",
      "defined": true
    },
    {
      "id": 55,
      "aspect": 4,
      "text": "MR1",
      "description": "Meeting room",
      "defined": true
    },
    {
      "id": 56,
      "aspect": 4,
      "text": "OF1",
      "description": "Open-plan office",
      "defined": true
    }
  ]
}
```

`data/cables/order.json` of the example `star_delta_starter`, the order of its cables:

```json
[
  "0.142"
]
```

## Code

`RULES` in `crates/openecraft-core/src/storage.rs`.

## Commands

- `list_devices`: the devices with their parts
- `rename_device`: change a device tag everywhere
- `add_device_part`: add a part to a device
- `find_device`: the files and lines of a device tag
- `show_file`: the file with the name of every ID in it
- `check_files`: problems of the files with file and line
