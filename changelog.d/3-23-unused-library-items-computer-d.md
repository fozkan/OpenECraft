- **Remove unused library items:** Project maintenance finds the symbols, title blocks, plot frames, layers,
  schemes, definitions and other library items of the project that nothing in it refers to, lists them by kind and
  removes the ticked kinds in one undo step. Whatever a page, a format, a setting, a script or a revision
  mentions stays; items used by hand, such as page templates and scripts, stay and are named. On the command
  line and for AI agents: `remove_unused_library_items`, which only lists unless `--dry_run false` is given.
