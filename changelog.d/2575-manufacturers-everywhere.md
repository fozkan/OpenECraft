- **One list of manufacturers for everything that uses a parts database (#2575):** the import of EPLAN projects uses the
  list of the parts database of the editor. On the command line and the MCP server, `--parts_database <folder or file>`
  names the parts folder or JSON parts database whose list the imports of projects and EPLAN symbols use, otherwise they
  use that of the chosen parts server; `check_parts` uses the list of the folder or file it checks. A parts server keeps
  a list of its own, which its search, filters, dashboard and imports follow; *Manufacturers* in the parts manager shows
  it, and users who may edit the catalogs of the whole server change it. *Download into database* in the editor takes its
  entries over. The rights on a parts server still go by the built-in names.
