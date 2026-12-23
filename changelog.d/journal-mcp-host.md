- **An MCP server hosts its project folder:** an MCP server (`openecraft-cli mcp`) that
  opens a project folder no other program has open keeps an operation journal of its own,
  as the editor does: every change of the agent is safe at once, and the files are written
  after a short pause, when another program asks and when the server ends. Between the
  tool calls it answers the other programs: a command line run or a second MCP server
  joins it, an editor that opens the folder shows the agent's changes at once, and the
  pre-commit hook's `fold_journal` reaches it. When the server ends or is killed, the
  editor takes over the folder without losing a change.
  The tools that read the files of the folder from the disk (`show_file`, `check_files`,
  `find_device`, `fmt`, `copy_project`, `convert_project`, `reorganize_project`) find
  every change of the agent in them, and files another program changed meanwhile are
  read again with a warning, with the changes of the agent made on them again; where both
  changed one value, the other program's stays.
  Each change of the agent is on the disk before the tool answers, and an `open_project`
  or a `save_project` elsewhere that fails no longer lets go of the folder.
  A change that needs the newest file format waits in the journal until `save_project`
  with `upgrade` writes it, which keeps the original beside the folder.
  `save_project` onto a project folder another program has open is refused.
  While its tools work on a branch the server lets go of the folder, and hosts or joins it again afterwards.
