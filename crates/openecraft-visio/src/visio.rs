//! Microsoft Visio (`.vsdx` and `.vdx`) export and import.
//!
//! - **Export** writes a standard multi-page Visio 2013+ Open Packaging Conventions
//!   archive (`.vsdx`), drawing every selected page through [`openecraft_core::render::Draw`]
//!   so lines, polygons, circles, curves, texts and placed symbols (grouped by device)
//!   match the PDF and SVG output in exact millimetre scale.
//! - **Import** reads `.vsdx` ZIP packages and `.vdx` Visio XML drawings, converting
//!   each Visio page (including nested group transforms, geometry paths, ellipses,
//!   1D connectors, colours, dash styles and texts) into schematic pages of an
//!   OpenECraft project. Shapes placed from a master (stencil) take what they do not
//!   say themselves from it: geometry, size, styles, text and the shapes of a group.

pub mod export;
pub mod import;

#[cfg(test)]
mod tests;

pub use export::{export_document, export_pages, export_pages_with};
pub use import::{import, import_with, Import, Options};
