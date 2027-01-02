- **Classes of parts and import schemes for BMEcat catalogs (F13.14, #3168):** a part has a class of a classification
  system such as ECLASS, chosen from the tree of the last BMEcat catalog or of a CSV list you open (*Choose class…* in
  the part editor and after an import). The program brings no classes of its own. An import scheme of parts (pane
  *Schemes*) says for the catalogs of a supplier which prefix and pattern the part numbers get, which property each
  feature goes to and which product group a class has; the next catalog of that supplier is read with it by itself.
  Commands `set_parts_import_scheme`, `import_catalog_parts`, `list_part_classes`, `set_part_class` and `parts_import`
  with `scheme`.
