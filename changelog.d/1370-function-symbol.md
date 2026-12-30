- **Symbol of a part function:** in the *Functions* tab of the part editor each function of a part can name the symbol it
  is placed with (a built-in one, one of the project or a symbol variant of the part), and one function can be marked as
  the default the part is placed with. The check `part_symbols` reports a function whose symbol the project does not have
  or that has another number of connection points; the built-in symbol of its kind is placed instead. The commands
  `list_part_functions` and `set_part_function` do the same (#1370).
