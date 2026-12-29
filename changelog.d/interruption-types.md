- **Incoming and outgoing interruption points:** the properties show both types as pictures, for the point being placed
  (Tab: the other type) and for placed ones. The shipped symbol draws them with a filled arrow in the direction of flow,
  so that both ends of a conductor point the same way and connect. Points without a type keep their drawing; those whose
  direction was set already get the new arrow. Command: `set_interruption_direction` (#2418).
- **Names of several interruption points:** the properties of several selected points give all of them one name or each
  its own, with Enter to the next one. Command: `rename_interruption_points` (#2418).
- **Properties of several symbols:** the choice of one kind tells symbols apart (coils, contacts, interruption points,
  …), and the settings of interruption points are shown only when nothing else is among the shown elements (#2418).
