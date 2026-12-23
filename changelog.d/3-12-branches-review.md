- **Merging a project branch:** a renumbering of devices on one side no longer refuses the merge, and a branch that was
  merged before is merged again only when you confirm it (`branch_merge --again`), because that brings back what the
  project changed or removed since.
- **The branch shown is named** in the window title, the project tab, the ribbon, the status bar and *File*; it can no
  longer be checked in to Vault as the next version of the project.
- **Safer branches:** the files of a branch are flushed to the disk before they replace the old ones, and the steps for a
  branch discarded and made again under its name by another program are not written to the new one.
- **An AI agent kept on a branch** (`OPENECRAFT_MCP_BRANCH`) can no longer replace an existing file with
  `extract_subproject` or `archive_project`, and a branch name that is not valid text no longer leaves it on the project.
