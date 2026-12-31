- **EPLAN symbol libraries in the editor:** *Import symbol library…* lists the symbols of an EPLAN symbol library export
  (`.esl`) or project export in the import preview, where the symbols to take are ticked and added in one undo step.
  Before, it stopped with "The project has no unresolved EPLAN symbols". Symbols the project already has stay as they are.
  On the command line `import_into` reads a whole library (#2692).
- **Parts with EPLAN symbols move into the parts folder:** a part whose imported symbols have coordinates such as `60.0`
  no longer keeps the whole parts database out of its parts folder ("did not come back from the folder as it was"). Parts
  the folder cannot hold are named and kept in `not-moved.json`, the others are moved (#2692).
