- **Devices without a schematic:** a part dragged onto a face of a cabinet becomes a new device there, with the function definition
  of its product group, the next free tag and the accessories its part requires. Command: `place_part_device`. A device without a
  symbol shows the property groups of that function definition (roadmap F16.2, #1923).
- **Clearances by hand:** the free space above, below, left and right of a device or accessory, in its properties and in *Placement
  options*. They go before those of the part. Devices placed in a row and repeated items keep the clearances of both, those of their
  parts too. Commands: `clearance_above`, `clearance_below`, `clearance_left` and `clearance_right` of the commands that place
  devices and accessories and of `set_panel_item` (roadmap F16.2, #1923).
- **Size of the part:** a device or accessory whose size was changed by hand takes that of its part again, `part_size` of
  `set_panel_item` (roadmap F16.2, #1923).
