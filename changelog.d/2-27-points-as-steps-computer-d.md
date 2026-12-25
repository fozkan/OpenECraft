- **One list decides how routes run (roadmap 2.27):** the control points of a route laid by hand, and the
  route it runs beside, are now a rule in the list of routing rules, with a place you can change. The
  highest rule that can be followed leads: a rule for ducts above the one that lays a wire by hand wins, and
  so does a general one; the check *Routing rules* names the points that are not used then. New points go to
  the head of the list, below the rules the wire has of its own. Projects with control points are converted
  when they are opened, and their routes stay as they are, with one exception: for a wire with control
  points and a rule of its own, the general rules now hold beside its own rule. The project file has the
  new format 2026.12.24.
- **Merging routes laid by hand:** two branches that change different routes merge without a conflict, also
  when only one of them was opened by the new version.
- **A route beside several others (roadmap 2.27):** one routing rule can lay a route beside several routes, one
  after the other: for example out of a full duct beside one wire, then by the automatic routing, and further on
  beside another one. In the command line `follow_route` adds such a stretch with `stretch`.
