- **When nothing can be written (roadmap 3.26):** if neither the operation journal nor the project files can be
  written (disk full, share gone, folder read-only), the status bar and one message now say that the changes are only
  in memory and what to do: keep the program open, free space, allow writing or restore the connection, or save the
  project in another place. Before, the message said that each change goes into the project files at once. The message
  is its own while the files wait for an answer about the file format or for a job, and in the browser, where Save
  downloads the project. Save as reads drawings again that could not be read before.
