- **Symbols that parts name:** before a symbol of the project is deleted, the symbol editor lists the parts that name it, by
  a function, as their own symbol or on installation plans, and asks; the built-in symbol of the kind stands in for it.
  The commands `delete_symbol_definition`, `retire_symbol_definition` and `remove_library_item` answer with these parts
  (`parts`). A symbol that only a part names is not removed as unused (#1370).
- **Symbol of a part on installation plans:** it follows when its symbol gets another key, on a paste into a project that
  has a different symbol of that key and when the keys of symbols from DXF drawings of older files are renewed (#1370).
