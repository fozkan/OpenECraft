# Client: `data/clients/<number>.json`

## What it holds

One client number of the project: `number`, `name` and, for a working copy, the `computer`
that took it. Every working copy that edits the
project (a computer, an agent) takes a client number, and every object it creates gets an
ID `<client>.<counter>` from it, so two copies never make the same ID. Client 0 (`local`) is
the project's own; its counter is `data/next_id.json`. Where a file holds an ID as a number it
is `client × 2^47 + counter`: counter 17 of client 0 is `17`.

## Rules

- An object ID with a client number that has no file here is reported by `check_files` as
  `client_without_file`.
- An agent editing files by hand takes IDs of its own client: the highest counter of that
  client in the project plus one. Never take a counter another client uses.
- Never delete a client file while objects carry its number.

## Example

`data/clients/0.json` of every project:

```json
{
  "name": "local",
  "number": 0
}
```

## Code

`crates/openecraft-model/src/working_copy.rs`, `crates/openecraft-model/src/objectid.rs`.

## Commands

- `resolve_client_clash`: two copies that took the same client number
- `check_files`: problems of the files with file and line
