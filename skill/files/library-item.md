# Library item: `library/<standard>/<kind>/<stem>.json`

## What it holds

One item of the project's library in a small envelope: `id` (a UUID, hidden and permanent),
`name`, `format`, `kind`, `standard`, `key` and the item itself as `item`. The kinds are the
folder names: `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `property`,
`function_definition`, `report_scheme`, `page_template`, `layer`, `dictionary` and more
(`KINDS` in the code). `library/<standard>/<kind>.order.json` is the order of the items of a
kind. The standard is `general` until a project uses standards.

## Rules

- The `key` is the item's name within its kind; the `id` follows the item through a rename.
  Keep the `id` when you change an item; a new item gets a new UUID or none (the engine
  derives one).
- An item's revisions are lines of `history/`, written by the engine when it reads a
  changed file: a file holds no hash, revision or date.
- A file not in the canonical form merges badly in git: run `fmt`.

## Example

`library/general/property/user.drive_power~e57d0f68.json` of the example `star_delta_starter`:

```json
{
  "id": "74e4fa65f69331c2e13044d5056272be",
  "name": "Drive power",
  "format": 1,
  "kind": "property",
  "standard": "general",
  "key": "user.drive_power",
  "item": {
    "id": "0.65536",
    "name": "Drive power",
    "key": "user.drive_power",
    "class": "Device",
    "group": "Drive",
    "type": "Quantity",
    "unit": "kW",
    "description": "Rated power of the drive",
    "unit_group": "power"
  }
}
```

## Code

`crates/openecraft-core/src/storage/library.rs`.

## Commands

- `library_history`: the items with their hash and revisions
- `sync_library`: take newer items from another folder
- `list_symbols`: the symbols
- `list_macros`: the macros
- `check_files`: problems of the files with file and line
