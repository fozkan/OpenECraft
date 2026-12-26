- **PLC points and drives (F10.1):** a PLC point belongs to a function definition group (I/O,
  power supply, card supply or variable) and may name the subdevice of its card
  (`set_plc_point`). Card and power supply points get no address and are listed apart (`CS`,
  `PS`) in the PLC overview and the assignment list; several may share one description. The
  points of a subdevice are addressed from its start bytes. A function joins up to 64 drives by
  name with a device type, which a function without one takes from its part (`set_drive`,
  `get_drives`); the PLC pane lists the functions by drive. The PLC hardware check reports a
  point that names a subdevice its card lacks.
