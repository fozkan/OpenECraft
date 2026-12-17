//! Faceted solids (`FACETED_BREP`): planar faces bounded by `POLY_LOOP`s, the form in
//! which mesh models are written to STEP (the 3D exports of OpenECraft among them).
use super::*;

/// A planar face of a faceted solid: its outer loop, wound around the outward normal,
/// and its colour.
pub(super) struct Facet {
    pub points: Vec<[f64; 3]>,
    pub color: Option<[u8; 3]>,
}

fn flag(p: Option<&Parameter>) -> bool {
    !matches!(p.and_then(string), Some("F"))
}

impl Source<'_> {
    pub(super) fn is_faceted(&self, id: u64) -> bool {
        self.part(id, "FACETED_BREP").is_some()
    }

    fn point(&self, id: u64) -> Option<[f64; 3]> {
        let c: Vec<f64> = list(self.part(id, "CARTESIAN_POINT")?.get(1)?).iter().map(number).collect::<Option<_>>()?;
        (c.len() == 3).then(|| [c[0], c[1], c[2]])
    }

    /// The outer loop of a face (`FACE_SURFACE`, `FACE` or an `ORIENTED_FACE` of one).
    /// Inner loops (holes) are not read.
    fn outer_loop(&self, mut face: u64) -> Option<Vec<[f64; 3]>> {
        let mut reversed = false;
        for _ in 0..64 {
            let Some(p) = self.part(face, "ORIENTED_FACE") else { break };
            reversed ^= !flag(p.get(3));
            face = p.get(2).and_then(reference)?;
        }
        let p = self.part(face, "FACE_SURFACE").or_else(|| self.part(face, "FACE"))?;
        let bounds: Vec<u64> = list(p.get(1)?).iter().filter_map(reference).collect();
        let outer = bounds.iter().copied().find(|&b| self.part(b, "FACE_OUTER_BOUND").is_some()).or_else(|| (bounds.len() == 1).then(|| bounds[0]))?;
        let bound = self.part(outer, "FACE_OUTER_BOUND").or_else(|| self.part(outer, "FACE_BOUND"))?;
        reversed ^= !flag(bound.get(2));
        let poly = self.part(bound.get(1).and_then(reference)?, "POLY_LOOP")?;
        let mut points: Vec<[f64; 3]> = list(poly.get(1)?).iter().map(|p| reference(p).and_then(|id| self.point(id))).collect::<Option<_>>()?;
        if reversed {
            points.reverse();
        }
        (points.len() >= 3).then_some(points)
    }

    /// The faces of a `FACETED_BREP`, each with its own colour or `default`.
    pub(super) fn facets(&self, id: u64, colors: &BTreeMap<u64, [u8; 3]>, default: Option<[u8; 3]>) -> Result<Vec<Facet>, String> {
        let shell = self.part(id, "FACETED_BREP").and_then(|p| p.get(1)).and_then(reference).ok_or_else(|| format!("STEP faceted solid #{id} has no shell"))?;
        let faces = self.part(shell, "CLOSED_SHELL").and_then(|p| p.get(1)).ok_or_else(|| format!("missing STEP shell #{shell}"))?;
        let mut facets = Vec::new();
        for face in list(faces).iter().filter_map(reference) {
            let points = self.outer_loop(face).ok_or_else(|| format!("STEP face #{face} is not a polygon"))?;
            facets.push(Facet { points, color: self.face_color(face, colors).or(default) });
        }
        Ok(facets)
    }
}

#[cfg(test)]
mod tests;
