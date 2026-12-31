# Part: `library/<standard>/part/<prefix>/<rest>.json`

## What it holds

One part of the project's parts list, in the envelope of a library item
([library-item.md](library-item.md)) with the part record as `item`: `number`
(`SIE.3RT2015-1BB41`), type and order number, manufacturer, description, product groups,
price, technical data and the function templates. A split project (`.oecp`) keeps the record
alone in `data/parts/<prefix>/<rest>.json`.

The name is a safe form of the number: `<prefix>` is the text before the first `.` of the
number (`_` without one), in upper case; `<rest>` the text after it, characters a file system
refuses escaped as `%` and two hex digits (`/` as `%2F`, so `TB.LNPG/M63` is
`TB/LNPG%2FM63.json`), and `~` with eight hex digits of a hash when the
number has lower-case letters or is long. Read the number from the file, never from its name.
The number itself keeps every `/`.
The order of the parts is `library/<standard>/part.order.json` (`<prefix>/<rest>` per part).

## Rules

- The part number inside the file is the identity; two numbers that differ only in case
  are two parts.
- A device names its part by `number` ([record.md](record.md)); a number no part has is
  reported by the checks.

## Example

`library/general/part/GEN/JMP-2.5-2.json` of the demo:

```json
{
  "id": "472979ddf41c09d879b45e5f4fe74f6b",
  "name": "GEN.JMP-2.5-2",
  "format": 1,
  "kind": "part",
  "standard": "general",
  "key": "GEN.JMP-2.5-2",
  "item": {
    "number": "GEN.JMP-2.5-2",
    "type_number": "JMP-2.5-2",
    "order_number": "JMP-2.5-2",
    "manufacturer": "Generic",
    "supplier": "Generic distribution",
    "description": "Plug-in jumper 2 poles for terminal 2.5 mm²",
    "note": "",
    "top_group": "Electrical",
    "group": "Terminals",
    "subgroup": "Jumper",
    "identifier": "",
    "price": 0.5,
    "currency": "EUR",
    "price_unit": 1,
    "pack_quantity": 1,
    "quantity_unit": "pcs",
    "voltage": "",
    "current": "",
    "power": "",
    "tech_data": "Poles: 2",
    "certificates": "",
    "datasheet": "",
    "width": 0,
    "height": 0,
    "depth": 0,
    "weight": 0.001,
    "mounting": "",
    "functions": [],
    "accessories": []
  }
}
```

## Code

`crates/openecraft-parts/src/part_file.rs` (re-exported as `openecraft_core::storage::part_file`), `crates/openecraft-parts/src/quality.rs`, `crates/openecraft-parts/src/lib.rs`.

## Commands

- `parts_get`: a part from the parts server
- `assign_part`: give a device a part
- `check_parts`: the checks of the parts
- `check_files`: problems of the files with file and line
