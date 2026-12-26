- **Pull requests of a project on GitHub:** `setup_git --workflow` writes a GitHub workflow into the repository of a
  project folder. On every pull request it fails for a damaged or half-merged file and for errors of the project check,
  and lists the pages that look different with a link to their pictures.
- **`changed_pages`:** the command line lists the pages that look different since a git revision, with a picture of each.
- **Pictures of pages:** a text with a control character, such as the line break of a text pasted from Word, no longer makes
  the SVG file unreadable and the PNG picture fail.
