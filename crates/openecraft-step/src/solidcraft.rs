use crate::import::{body_shells, mesh_shells_with};
use crate::parasolid::{basis, triangulate, Spline};
use crate::ir::{cross, dot, nurbs_surface, plane, prepare, sub, unit, EdgeCurve, EdgeGeometry, Model, V3};
use cadmpeg_ir::ids::{EdgeId, VertexId};
use cadmpeg_ir::topology::Sense;
use monstertruck_io::cadmpeg::{to_bodies, ImportedSheet};
use monstertruck_meshing::prelude::*;
use openecraft_core::solidcraft::{self as sc, Brep, Curve, Shape, Surface};
use openecraft_parts::import3d::ImportOptions;
use openecraft_parts::Mesh3d;
use std::f64::consts::TAU;

/// Points on a sampled curve per full turn, and along a free-form curve.
const TURN_SAMPLES: usize = 48;
const CURVE_SAMPLES: usize = 24;
/// Steps of a grid over a surface per knot span of a curved direction.
const SPAN_STEPS: usize = 12;

/// A B-spline of the file with its degree; None if knots and poles do not match.
fn spline(s: &sc::Spline) -> Option<Spline> {
    let (knots, poles) = s.poles()?;
    let degree = knots.len().checked_sub(poles.len() + 1)?;
    (degree >= 1 && !poles.is_empty() && poles.iter().all(|p| p[3].abs() > 1e-12)).then(|| Spline { degree, knots: knots.to_vec(), poles })
}

/// The circle of an edge as angles from its x axis towards its y axis.
struct Circle {
    center: V3,
    x: V3,
    y: V3,
    radius: f64,
}

impl Circle {
    fn new(frame: &sc::Frame, radius: f64) -> Circle {
        Circle { center: frame.origin, x: unit(frame.x_axis), y: unit(frame.y_axis), radius }
    }
    fn angle(&self, p: V3) -> f64 {
        let d = sub(p, self.center);
        dot(d, self.y).atan2(dot(d, self.x))
    }
    fn at(&self, t: f64) -> V3 {
        let (c, s) = (self.radius * t.cos(), self.radius * t.sin());
        [0, 1, 2].map(|k| self.center[k] + self.x[k] * c + self.y[k] * s)
    }
    /// Angles from `start` to `end` turning from x towards y (a full turn when equal).
    fn range(&self, start: V3, end: V3) -> (f64, f64) {
        let t0 = self.angle(start);
        let mut t1 = self.angle(end);
        while t1 <= t0 + 1e-9 {
            t1 += TAU;
        }
        (t0, t1)
    }
}

/// The geometry of an edge between its vertices.
enum EdgeShape {
    Line,
    Spline(Spline, [f64; 2]),
    Circle(Circle, (f64, f64)),
}

fn edge_shape(brep: &Brep, edge: &sc::Edge) -> EdgeShape {
    let [a, b] = edge.vertices.map(|v| brep.vertices[v].point);
    if let Some(s) = edge.nurbs.as_ref().and_then(spline) {
        return EdgeShape::Spline(s, edge.interval);
    }
    match &edge.curve {
        Curve::Circle { frame, radius } => {
            let circle = Circle::new(frame, *radius);
            let range = circle.range(a, b);
            EdgeShape::Circle(circle, range)
        }
        _ => EdgeShape::Line,
    }
}

impl EdgeShape {
    /// Points from the start vertex `a` to the end vertex `b`.
    fn sample(&self, a: V3, b: V3) -> Vec<V3> {
        let mut points: Vec<V3> = match self {
            EdgeShape::Line => vec![a, b],
            EdgeShape::Spline(s, [t0, t1]) => (0..=CURVE_SAMPLES).map(|k| s.at(t0 + (t1 - t0) * k as f64 / CURVE_SAMPLES as f64)).collect(),
            EdgeShape::Circle(c, (t0, t1)) => {
                let steps = ((t1 - t0) / TAU * TURN_SAMPLES as f64).ceil().max(2.0) as usize;
                (0..=steps).map(|k| c.at(t0 + (t1 - t0) * k as f64 / steps as f64)).collect()
            }
        };
        let n = points.len();
        points[0] = a;
        points[n - 1] = b;
        points
    }

    /// The point halfway along (for splitting a closed edge).
    fn middle(&self, a: V3, b: V3) -> V3 {
        match self {
            EdgeShape::Line => [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0),
            EdgeShape::Spline(s, [t0, t1]) => s.at((t0 + t1) / 2.0),
            EdgeShape::Circle(c, (t0, t1)) => c.at((t0 + t1) / 2.0),
        }
    }

    /// The model curve of the part of the edge from parameter share `from` to `to`.
    fn curve(&self, a: V3, b: V3, from: f64, to: f64) -> EdgeCurve {
        let along = |t0: f64, t1: f64| [t0 + (t1 - t0) * from, t0 + (t1 - t0) * to];
        match self {
            EdgeShape::Line => (EdgeGeometry::Line { origin: a, direction: unit(sub(b, a)) }, None),
            EdgeShape::Spline(s, [t0, t1]) => (EdgeGeometry::Nurbs(s.clone()), Some(along(*t0, *t1))),
            EdgeShape::Circle(c, (t0, t1)) => (EdgeGeometry::Circle { center: c.center, axis: cross(c.x, c.y), x_axis: c.x, radius: c.radius }, Some(along(*t0, *t1))),
        }
    }
}

/// The model of chosen faces of a B-rep as one sheet body.
struct Builder<'a> {
    brep: &'a Brep,
    ir: Model,
    vertex_ids: Vec<Option<VertexId>>,
    /// The model edges of each edge, from its start to its end vertex.
    edge_ids: Vec<Option<Vec<EdgeId>>>,
}

impl<'a> Builder<'a> {
    fn new(brep: &'a Brep) -> Builder<'a> {
        Builder { brep, ir: Model::new(), vertex_ids: vec![None; brep.vertices.len()], edge_ids: vec![None; brep.edges.len()] }
    }

    fn vertex(&mut self, v: usize) -> Option<VertexId> {
        if let Some(id) = &self.vertex_ids[v] {
            return Some(id.clone());
        }
        let id = self.ir.vertex(self.brep.vertices[v].point)?;
        self.vertex_ids[v] = Some(id.clone());
        Some(id)
    }

    /// The model edges of an edge; a closed edge is split in two (the tessellator
    /// cannot trim with an edge that starts where it ends).
    fn edge(&mut self, e: usize) -> Option<Vec<EdgeId>> {
        if let Some(ids) = &self.edge_ids[e] {
            return Some(ids.clone());
        }
        let edge = self.brep.edges.get(e)?;
        let [va, vb] = edge.vertices;
        let (a, b) = (self.brep.vertices.get(va)?.point, self.brep.vertices.get(vb)?.point);
        let shape = edge_shape(self.brep, edge);
        let (sa, sb) = (self.vertex(va)?, self.vertex(vb)?);
        let ids = if va == vb {
            if matches!(shape, EdgeShape::Line) {
                return None;
            }
            let m = self.ir.vertex(shape.middle(a, b))?;
            vec![self.ir.edge(shape.curve(a, b, 0.0, 0.5), sa, m.clone())?, self.ir.edge(shape.curve(a, b, 0.5, 1.0), m, sb)?]
        } else {
            vec![self.ir.edge(shape.curve(a, b, 0.0, 1.0), sa, sb)?]
        };
        self.edge_ids[e] = Some(ids.clone());
        Some(ids)
    }

    /// Adds a face to the next body; false if its surface or boundary cannot be represented.
    fn face(&mut self, face: usize, outward: bool) -> bool {
        let f = &self.brep.faces[face];
        let geometry = match (&f.surface, f.nurbs.as_ref().and_then(|n| n.poles())) {
            (Surface::Plane { origin, u_axis, v_axis }, _) => plane(*origin, cross(*u_axis, *v_axis), *u_axis),
            (_, Some((u_knots, v_knots, rows))) => {
                let (nu, nv) = (rows.len(), rows.first().map_or(0, Vec::len));
                if nu < 2 || nv < 2 || rows.iter().any(|r| r.len() != nv) || u_knots.len() <= nu + 1 || v_knots.len() <= nv + 1 || rows.iter().flatten().any(|p| p[3].abs() <= 1e-12) {
                    return false;
                }
                nurbs_surface((u_knots.len() - nu - 1, u_knots), (v_knots.len() - nv - 1, v_knots), &rows)
            }
            _ => None,
        };
        let Some(geometry) = geometry else { return false };
        // The model edges along each loop: the coedges are listed against the loop,
        // each one turned round makes it run anticlockwise about the surface normal, and
        // the loop turned round again about the one of a face the other way.
        let mut rings: Vec<Vec<(EdgeId, Sense)>> = Vec::new();
        for lp in f.loops.iter().filter(|l| !l.edges.is_empty()) {
            let mut uses = Vec::new();
            for c in &lp.edges {
                let Some(mut ids) = self.edge(c.edge) else { return false };
                let sense = if c.forward { Sense::Reversed } else { Sense::Forward };
                if sense == Sense::Reversed {
                    ids.reverse();
                }
                uses.extend(ids.into_iter().map(|e| (e, sense)));
            }
            if !outward {
                uses.reverse();
                uses.iter_mut().for_each(|(_, sense)| *sense = if *sense == Sense::Forward { Sense::Reversed } else { Sense::Forward });
            }
            rings.push(uses);
        }
        !rings.is_empty() && self.ir.face(geometry, outward, rings).is_some()
    }

    /// One sheet body of the faces (with whether each one's outside is along its
    /// surface normal); returns the faces that were left out.
    fn body(&mut self, faces: &[(usize, bool)]) -> Vec<usize> {
        let rest = faces.iter().filter(|&&(f, outward)| !self.face(f, outward)).map(|&(f, _)| f).collect();
        self.ir.body();
        rest
    }

    fn shells(mut self) -> Result<Vec<ImportedSheet>, String> {
        prepare(&mut self.ir.ir);
        Ok(to_bodies(&self.ir.ir, "SolidCraft").map_err(|e| e.to_string())?.into_iter().flat_map(body_shells).collect())
    }
}

/// Triangles of a face from its boundary alone: each loop sampled along its edges,
/// the polygon ear-clipped in its best-fitting plane.
fn boundary_triangles(brep: &Brep, face: usize) -> Vec<[V3; 3]> {
    let mut rings = Vec::new();
    for lp in &brep.faces[face].loops {
        let mut ring: Vec<V3> = Vec::new();
        // In loop order: the list from its end, each coedge as it says.
        for c in lp.edges.iter().rev() {
            let Some(edge) = brep.edges.get(c.edge) else { continue };
            let (Some(a), Some(b)) = (brep.vertices.get(edge.vertices[0]), brep.vertices.get(edge.vertices[1])) else { continue };
            let (a, b) = (a.point, b.point);
            let mut points = edge_shape(brep, edge).sample(a, b);
            if !c.forward {
                points.reverse();
            }
            points.pop();
            ring.extend(points);
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    triangulate(rings)
}

/// Triangles of a face bounded by nothing but its seams (every edge of its loops used
/// twice, as on a torus or a whole sphere): a grid over the whole parameter range of
/// its NURBS form, wound about its outside. The tessellator cannot place such
/// boundaries on the surface.
fn seamed_grid(brep: &Brep, face: usize, outward: bool) -> Option<Vec<[V3; 3]>> {
    let f = &brep.faces[face];
    let uses: Vec<usize> = f.loops.iter().flat_map(|l| l.edges.iter().map(|c| c.edge)).collect();
    if uses.is_empty() || uses.iter().any(|e| uses.iter().filter(|x| *x == e).count() != 2) {
        return None;
    }
    let (u_knots, v_knots, rows) = f.nurbs.as_ref()?.poles()?;
    let (nu, nv) = (rows.len(), rows.first().map_or(0, Vec::len));
    let (du, dv) = (u_knots.len().checked_sub(nu + 1)?, v_knots.len().checked_sub(nv + 1)?);
    if nu < 2 || nv < 2 || rows.iter().any(|r| r.len() != nv) || du == 0 || dv == 0 {
        return None;
    }
    let at = |u: f64, v: f64| {
        let ((su, bu), (sv, bv)) = (basis(u_knots, du, nu, u), basis(v_knots, dv, nv, v));
        let mut h = [0.0; 4];
        for (i, a) in bu.iter().enumerate() {
            for (j, b) in bv.iter().enumerate() {
                let p = rows[su - du + i][sv - dv + j];
                for c in 0..4 {
                    h[c] += a * b * p[c];
                }
            }
        }
        [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
    };
    // The parameters of the grid: the knots of each span and steps between them.
    let steps = |knots: &[f64], degree: usize, count: usize| {
        let mut out = vec![knots[degree]];
        let parts = if degree == 1 { 1 } else { SPAN_STEPS };
        for w in knots[degree..=count].windows(2).filter(|w| w[1] > w[0]) {
            out.extend((1..=parts).map(|k| w[0] + (w[1] - w[0]) * k as f64 / parts as f64));
        }
        out
    };
    let (us, vs) = (steps(u_knots, du, nu), steps(v_knots, dv, nv));
    let grid: Vec<Vec<V3>> = us.iter().map(|&u| vs.iter().map(|&v| at(u, v)).collect()).collect();
    let mut out = Vec::new();
    for i in 0..us.len() - 1 {
        for j in 0..vs.len() - 1 {
            let (a, b, c, d) = (grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]);
            // Anticlockwise in (u, v): along the surface normal.
            for t in [[a, b, c], [a, c, d]] {
                out.push(if outward { t } else { [t[0], t[2], t[1]] });
            }
        }
    }
    (out.iter().flatten().all(|p| p.iter().all(|c| c.is_finite()))).then_some(out)
}

/// The faces of a B-rep with whether the outside of each is along its surface normal.
fn sided_faces(brep: &Brep) -> Vec<(usize, bool)> {
    let mut faces: Vec<(usize, bool)> = brep.shells.iter().flat_map(|s| s.faces.iter()).filter(|f| f.face < brep.faces.len()).map(|f| (f.face, !f.forward)).collect();
    // Faces in no shell (sheets) keep the side of their surface.
    for f in 0..brep.faces.len() {
        if !faces.iter().any(|(g, _)| *g == f) {
            faces.push((f, true));
        }
    }
    faces
}

/// The shells of a B-rep and the triangles of the faces the tessellator cannot carry
/// (filled from their boundary).
fn convert(brep: &Brep) -> (Vec<ImportedSheet>, Vec<[V3; 3]>) {
    let mut triangles = Vec::new();
    let mut faces = Vec::new();
    for (face, outward) in sided_faces(brep) {
        match seamed_grid(brep, face, outward) {
            Some(t) => triangles.extend(t),
            None => faces.push((face, outward)),
        }
    }
    let mut builder = Builder::new(brep);
    let mut rest = builder.body(&faces);
    let shells = match builder.shells() {
        Ok(shells) => shells,
        // One face the converter refuses must not lose the others: one at a time.
        Err(_) => {
            let mut shells = Vec::new();
            let tried: Vec<(usize, bool)> = faces.iter().copied().filter(|(f, _)| !rest.contains(f)).collect();
            for (face, outward) in tried {
                let mut single = Builder::new(brep);
                match single.body(&[(face, outward)]).is_empty().then(|| single.shells()) {
                    Some(Ok(s)) => shells.extend(s),
                    _ => rest.push(face),
                }
            }
            shells
        }
    };
    triangles.extend(rest.into_iter().flat_map(|f| boundary_triangles(brep, f)));
    (shells, triangles)
}

fn matrix4(m: &sc::Matrix) -> Matrix4 {
    Matrix4::new(m[0][0], m[0][1], m[0][2], m[0][3], m[1][0], m[1][1], m[1][2], m[1][3], m[2][0], m[2][1], m[2][2], m[2][3], m[3][0], m[3][1], m[3][2], m[3][3])
}

/// Reads a SolidCraft design (`.sc`, container or JSON) into a mesh in mm: the bodies
/// of its evaluated model, B-rep tessellated, placed by their components. Planes and
/// the NURBS form SolidCraft keeps of every curved face are tessellated exactly; faces
/// without one are filled from their boundary. With the import settings of the user.
pub fn parse_solidcraft(bytes: &[u8]) -> Result<Mesh3d, String> {
    parse_solidcraft_with(bytes, &crate::import_options())
}

/// Reads a SolidCraft design as [`parse_solidcraft`] with `options` (the tessellation
/// quality, the bodies kept and the up axis; designs are in millimetres).
pub fn parse_solidcraft_with(bytes: &[u8], options: &ImportOptions) -> Result<Mesh3d, String> {
    let design = sc::read(bytes)?;
    let mut shells = Vec::new();
    let mut extra: Vec<[[f32; 3]; 3]> = Vec::new();
    let place = |m: &sc::Matrix, p: V3| sc::transform(m, p).map(|c| c as f32);
    for body in &design.bodies {
        match &body.shape {
            Shape::Mesh { positions, triangles } => {
                for m in &body.placements {
                    extra.extend(triangles.iter().map(|t| t.map(|i| place(m, positions[i as usize]))));
                }
            }
            Shape::Brep(brep) => {
                let (converted, rest) = convert(brep);
                let placements: Vec<Matrix4> = body.placements.iter().map(matrix4).collect();
                shells.extend(converted.into_iter().map(|s| (s, placements.clone())));
                for m in &body.placements {
                    extra.extend(rest.iter().map(|t| t.map(|p| place(m, p))));
                }
            }
        }
    }
    mesh_shells_with(&shells, 1.0, &extra, options.tessellation.factor()).map(|(mesh, _)| options.finish(mesh))
}

#[cfg(test)]
mod tests;
