- **Backups of the parts server hold the shared libraries (#2863):** a backup and `--migrate-from` left out the libraries
  stored on the server, such as the forms of the company, without a message. A backup taken with an earlier version does
  not hold them: take a new one.
