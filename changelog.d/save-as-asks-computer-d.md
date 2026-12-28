- **Save as asks before it replaces a project you did not choose:** a project folder or split project saved among other
  files goes into a folder of its own. If a project is there already, the editor now asks before it replaces it; before, it
  was replaced without a word. The same holds for a name typed without its extension. If that project changes while the
  question is open, the editor asks again. A project folder that another program has open is no longer written over: Save
  as says so and changes nothing.
- **`convert_project` replaces no file you did not name:** without `output` it writes beside the file; when a project or
  file is there already, it now stops and names it. It also no longer converts a project folder in place while another
  program has it open.
