- **Wires through interruption points pair the ends as drawn:** where a wire states its junctions (*Explicit junctions*) or its
  page uses the drawn wire targets, the wire list and `list_connections` follow each wire through the interruption points of its
  name. A device with one wire to each of two devices on another page now gets these two wires; before, the second one
  ran between the two devices. Where such wires branch, only the devices of that branch are joined to each other. A cable
  core, harness, wiring mark or control point set for a wire that was never drawn stays in the project, but no longer
  applies: run the checks *Cable cores and shields*, *Harnesses*, *Wiring marks* and *Routing rules* and set it for the drawn wire (#2684).
