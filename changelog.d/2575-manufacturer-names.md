- **Imported parts carry the name of their manufacturer (#2575):** an EPLAN import (EDZ, parts XML, project export,
  Data Portal) enters `Siemens` instead of the code `SIE` as manufacturer and supplier, as the built-in catalogs do. Parts
  stored with a code are listed, filtered and sorted under the same name, in the editor and on the parts server, the
  search finds a part by code and name, and rights on the parts server hold for both. The part number and the export to
  EPLAN keep the code.
