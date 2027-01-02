- **Life cycle of user properties:** the property database shows in how many places each user property is used, filters
  the list to the used, unused or deprecated ones, and *Find where used* lists the objects, formats, library items,
  settings and revisions behind the number, with a jump to the objects. *Remove unused* removes exactly the properties
  nothing uses as one undo step; a property in use can no longer be deleted. A deprecated property keeps and shows its
  values but is not offered for new use. The same as commands: `find_property_uses`, `deprecate_property`,
  `remove_unused_properties` and `list_property_definitions` with `usage`.
- **Unused library items:** *Remove unused library items* no longer takes a user property that a report, view,
  comparison scheme or part names only by its short name.
