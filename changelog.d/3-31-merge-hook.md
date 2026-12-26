- **Check after a git merge:** `setup_git` registers a git hook that lists after every merge what both sides touched
  (`check_merged`), and the editor shows the same list as a message when it opens a project folder whose last commit is a
  merge. A `post-merge` hook that is there already is kept.
