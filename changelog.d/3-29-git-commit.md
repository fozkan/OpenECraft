- **Commit from the editor:** the Git pane commits the changes of a project with a message proposed from them, and other
  files with a tick. The last changes of the editor are written first and the files are checked, so that a broken project is
  not committed. What was staged elsewhere stays staged, a hook that refuses the commit shows its message, and one that does
  not end can be cancelled.
