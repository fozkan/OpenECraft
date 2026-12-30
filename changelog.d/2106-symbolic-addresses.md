- **Symbolic addresses of PLC points by target tracking:** with the project setting *Determine symbolic addresses of PLC
  points by target tracking* a point without a symbolic address of its own takes the tag of the device its connection
  leads to through terminals and plugs, else the last terminal or plug. With *Use the PLC address when the symbolic
  address search finds nothing* it takes its address otherwise, also a point *Without sensor / actuator search*. The
  symbol table exports, the PLC reports and the check for addresses used twice take the address shown; the command
  `set_plc_point` sets `symbolic` and `target_search` (#2106).
