- **Automatic values given again after a git merge:** `merge_renumber` (command line and MCP) gives the tags and wire
  numbers that both sides of a merge gave to different objects again on the incoming side, where they were given
  automatically: `-K5` on both branches becomes `-K5` and `-K6`. `dry_run` lists the new values first, and the change is
  one undo step. Typed values and page numbers are listed and stay.
