//! DXF drawings read into pages and symbols of a project of openecraft-core.

use openecraft_core::{dxf, dxf_geometry, frame, geom, graphics, interchange, model, ops, parts, symbols, symlib};
#[cfg(test)]
use openecraft_core::{analysis, sample};

pub mod dxf_import;
pub mod dxf_views;
