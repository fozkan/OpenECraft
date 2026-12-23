- **Clean up the history (roadmap 3.15):** `clean_history --before <day>` lists the operations of the days before that one
  in the history of a project folder and with `--dry_run false` removes them. The history keeps the hashes of what went, so
  `check` accepts it. An undo that reaches the removed steps says so.
