- **Links in a project folder:** archives and copies of a project folder no longer take along what a symbolic link or a
  junction in `models/`, `library/` or `history/` brings from outside the project folder: a folder from somebody else
  could put a private file of yours into an archive you pass on that way. An embedded document that is a link is read
  only when it holds the content its name stands for; otherwise the project does not open and the message names the
  file. The editor's message and the answers of
  `archive_project`, `copy_project` and `convert_project` (`left_out`) name the links left out. A link to a file the
  archive holds anyway is still taken. The daily backup and the snapshots of revisions leave such links out too; the
  comment of the backup names them.
