- **Command line beside the editor:** a run of the command line or the MCP server that
  opens a project folder the editor has open joins the editor instead of writing the
  files: the editor writes its changes into the files first, and every change of the run
  appears in the editor at once, in its undo history and its operation journal. A change
  the editor made meanwhile to the same value refuses the run's change. The editor answers
  also while minimised and for projects in windows of their own; a run whose editor closed
  writes the files alone, and joins the editor that opens the folder again.
- **Pre-commit hook:** `openecraft-cli fold_journal` asks the editor to write its
  operation journal into the files and fails while changes of the journal are not in
  them, so a commit of git waits for them.
- The editor writes its operation journal into the files when its window loses the focus.
