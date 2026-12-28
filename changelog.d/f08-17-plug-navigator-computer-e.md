- **Plugs, a line for each side:** the plug window lists the male and the female side of every pin in a line of its own,
  with housing, contacts, target, potential, cable core and function text; the pins of a coupled plug stand beside them.
  Contacts are set for one side in its line (`set_plug_contacts` with `side`). *Strips / plugs › Show as list* lists the
  sides of all plugs with a filter, sorting by a header and stored views (`plug_sides`). *Columns* chooses the columns of
  both, also properties, and stores them with a view of the project.
- **Views:** a filter, a group or a column of a view can use the names of connections, messages, comments, terminals, PLC
  channels and plug pins in a formula (`plug.side = "female"`), not only alone.
