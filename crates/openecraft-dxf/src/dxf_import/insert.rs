//! A drawing as graphics to place on an open page, like a picture, or as a macro.

use super::*;
use crate::graphics::map_shape;
use crate::model::macros::{Macro, MacroData};
use crate::ops::{Clip, ClipExt};
use openecraft_i18n::tr_fmt;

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

    /// The drawing at `scale` as a window macro, measured from its top left corner, which is the insertion handle. `file`,
    /// the name of its file, is its source and without the extension its name. Read it for an empty project, so that it
    /// brings all its layers.
    pub fn into_macro(self, scale: f32, file: &str) -> Result<Macro, String> {
        if self.clip.shapes.len() + self.clip.texts.len() > MAX_OBJECTS {
            return Err(tr_fmt!("The drawing has more than {} objects", MAX_OBJECTS));
        }
        let mut clip = self.into_clip(scale, ("", ""));
        let corner = clip.anchor.unwrap_or_default();
        for s in &mut clip.shapes {
            map_shape(s, |q| q - corner);
        }
        for t in &mut clip.texts {
            t.pos = t.pos - corner;
        }
        clip.anchor = Some(P::default());
        // JSON has no such numbers: a library file with one could not be read any more.
        let at = |q: &P| q.x.is_finite() && q.y.is_finite();
        let shape = |s: &Shape| at(&s.a) && at(&s.b) && s.pts.iter().all(at) && [s.width, s.sweep, s.angle].iter().all(|v| v.is_finite());
        let text = |t: &TextItem| at(&t.pos) && [t.size, t.angle, t.width, t.width_factor].iter().all(|v| v.is_finite());
        if !(clip.shapes.iter().all(shape) && clip.texts.iter().all(text)) {
            return Err(tr("The coordinates of the drawing are too large for a macro").into());
        }
        let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
        Ok(Macro { name: name.into(), data: MacroData { reference: file.into(), ..Default::default() }, clip, ..Default::default() })
    }
}
