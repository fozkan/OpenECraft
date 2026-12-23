- **Second editor on a project folder:** an editor that opens a project folder another
  editor has open joins it instead of keeping an operation journal of its own: its changes
  go to the first editor, and the first editor's changes appear in it. When the first
  editor closes or ends, the second takes over the folder: it replays what the journal of
  the first holds and keeps the changes the first never confirmed.
- A run of the command line whose editor was ended before it wrote its journal into the
  files replays what the journal holds before it writes the files alone.
- A project folder still being read for one window is not opened in a second window
  either, and Save as refuses it, as for a folder that is open.
  A second editor closed after the first ended hands its last changes on or writes them itself.
