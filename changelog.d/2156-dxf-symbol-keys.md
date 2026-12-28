- **Symbols from DXF and DWG blocks after reopening:** symbols made by `import_dxf` and `import_dwg` with
  `symbols` are found again when the project is opened later: `check` no longer reports them as unknown and
  `list_symbols` lists them. Projects saved by earlier versions are repaired when they are opened, with the
  pages, revisions, page templates and macros that use such symbols.
