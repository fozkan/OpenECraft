//! A drawing as graphics to place on an open page, like a picture.

use super::*;
use crate::ops::{Clip, ClipExt};

/// The graphics and texts of a drawing at its own size, with the layers the project lacks.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingClip {
    pub clip: Clip,
    /// Width and height in mm.
    pub size: P,
    /// Entity types that are not imported (hatches, images, …).
    pub skipped: Vec<String>,
}

impl DrawingClip {
    /// Reads a DXF drawing for `prj`, which stays as it is: the import runs on a copy.
    pub fn read(prj: &Project, text: &str) -> Result<Self, String> {
        let mut then = prj.clone();
        // Small texts keep their height: the drawing may be enlarged.
        let r = import_with(&mut then, text, "", 0, DxfOptions { fit: false, symbols: None }, 0.01)?;
        let page = &then.pages[r.page];
        let mut clip = Clip::new();
        clip.shapes = page.graphics().shapes().to_vec();
        clip.texts = page.texts.to_vec();
        clip.layers = then.layers.iter().filter(|l| !prj.layers.iter().any(|o| o.name == l.name)).cloned().collect();
        clip.anchor = Some(r.page_origin);
        Ok(DrawingClip { clip, size: r.source_max - r.source_min, skipped: r.skipped })
    }

    /// The clip at `scale`; what lies on no layer of the drawing goes to `shapes` and `texts`.
    pub fn into_clip(self, scale: f32, (shapes, texts): (&str, &str)) -> Clip {
        let mut clip = self.clip;
        clip.scale_drawing(scale);
        for s in clip.shapes.iter_mut().filter(|s| s.layer.is_empty()) {
            s.layer = shapes.into();
        }
        for t in clip.texts.iter_mut().filter(|t| t.layer.is_empty()) {
            t.layer = texts.into();
        }
        clip
    }
}
