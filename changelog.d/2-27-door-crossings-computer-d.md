- **Crossings of a door leaf (roadmap 2.27):** a door leaf can hold crossings, the places
  where wires, cables and tubes are to cross its hinge: each with its height, its width, the
  length of its loop, what it is for and the classes it admits. The commands are
  `add_door_crossing`, `edit_door_crossing`, `remove_door_crossing` and
  `list_door_crossings`; the new check *Door crossings* reports one that reaches beyond its
  leaf, overlaps another one or whose leaf is gone. They are stored and checked only: nothing
  is routed through them yet. Versions up to 0.1.7 refuse a project with a crossing.
