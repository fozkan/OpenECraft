//! DXF drawings read into pages and symbols of a project of openecraft-core.

use openecraft_core::{dxf, dxf_geometry, frame, geom, interchange, model, ops, structure, symbols, symlib};
#[cfg(test)]
use openecraft_core::{analysis, graphics, sample};

pub mod dxf_import;
