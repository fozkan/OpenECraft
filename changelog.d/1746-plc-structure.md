- **PLC structure (F10.1):** configuration projects group PLC stations for an exchange
  (`set_configuration_project`, `set_station configuration`). A PLC card carries its structure
  data: CPU with its CPU name, bus coupler, power supply, bus distribution device and placed on
  the head station of its rack (`set_plc_card`), and up to 12 subdevices with name, position,
  start bytes, data lengths, safety addresses and their identification (`set_plc_subdevice`).
  The cards of a rack keep a manual order (`move_plc_card`) in which `number_rack` numbers their
  slots. `set_plc_card` refuses a device that is no PLC device. The PLC hardware check reports a
  configuration project without a CPU on a main rack, CPU names missing or used twice, a card on
  a head station its rack lacks and incomplete or clashing subdevices.
