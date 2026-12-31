# Record groups: `data/cables/<c>.<a>-<b>.json`, `data/harnesses/…`, `data/devices/…`

## What it holds

Cables and harnesses, 16 records per file: a JSON object keyed by the record's ID written
`"<client>.<counter>"`, the file named by the client and the aligned range of the counter
(`data/cables/0.128-143.json` holds the counters 128 to 143 of client 0). A record whose
file would be larger than 64 KiB has a file of its own, `data/cables/<c>.<n>.json`, and goes
back to its group below 48 KiB. `data/cables/order.json` is the order of the list, by ID.

The rows of the devices, strips, plugs and PLC cards (`data/devices/`, `data/strips/`,
`data/plugs/`, `data/plc_cards/`) are grouped the same way by the ID of their device: the key
`"0.17"` is the device's ID, the row has no `id` of its own and the tag is in `names` of the
index (renaming a device changes only that line). These tables have no `order.json`. A group
file whose last row went stays as `{}`. A row keyed by a text instead of an ID has a file of
its own, `data/devices/<x>/<key>~<hash>.json` holding `{"<key>": {…}}`.

## Rules

- The key of a record is its `id` with the client: `"0.142"` holds `"id": 142` of client 0
  (for a device row: the ID of the device).
  A key that does not name the record's ID is `malformed_id`; a record in the group of
  another range is `wrong_file`.
- A new record goes into the group file of its counter; create the file if the range has
  none.
- A record referenced by ID elsewhere (a page's connection definition, a harness) must
  exist.

## Example

`data/cables/0.128-143.json` of the demo:

```json
{
  "0.136": {
    "id": 136,
    "tag": "-W1",
    "cable_type": "CBL-4G1.5",
    "cores": "BN BK GY GNYE",
    "cross_section": "1.5 mm²",
    "length": 15,
    "part": "GEN.CBL-4G1.5",
    "description": "Conveyor motor",
    "core_rows": [
      {
        "id": 173,
        "name": "BN",
        "connection": "22:1-34:0"
      },
      {
        "id": 174,
        "name": "BK",
        "connection": "25:1-34:1"
      },
      {
        "id": 175,
        "name": "GY",
        "connection": "28:1-34:2"
      },
      {
        "id": 176,
        "name": "GNYE",
        "connection": "31:1-34:3"
      }
    ]
  }
}
```

`data/devices/0.128-143.json` of the example `star_delta_starter`:

```json
{
  "0.143": {
    "parts": [
      {
        "id": 164,
        "number": "GEN.MOT-1.5KW-PTC",
        "count": 1
      }
    ]
  }
}
```

## Code

`Rule::Group` in `crates/openecraft-core/src/storage.rs`, `crates/openecraft-model/src/objectid.rs`.

## Commands

- `add_cable_definition`: place a cable definition
- `find_device`: the files and lines of a device tag, its row included
- `list_harnesses`: the harnesses
- `show_file`: the file with the name of every ID in it
- `check_files`: problems of the files with file and line
