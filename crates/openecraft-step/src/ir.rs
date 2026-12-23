//! The `cadmpeg` model as the readers of this crate build it (Parasolid, SolidCraft) and
//! hand it to `monstertruck`.

use crate::parasolid::Spline;
use cadmpeg_ir::eval::{admission::EvaluationAdmission, decode::curve_point_solved, nurbs_curve_parameter_domain};
use cadmpeg_ir::features::FinitePoint3;
use cadmpeg_ir::geometry::analytic::{CircleCurve, ConeSurface, CylinderSurface, LineCurve, PlaneSurface, SphereSurface, TorusSurface};
use cadmpeg_ir::geometry::nurbs::{NurbsCurve, NurbsPoleGrid, NurbsPoles3, NurbsSurface, NurbsSurfaceAxis};
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, Surface, SurfaceGeometry};
use cadmpeg_ir::identity_namespace;
use cadmpeg_ir::ids::{BodyId, CoedgeId, CurveId, EdgeId, FaceId, LoopId, PointId, RegionId, ShellId, SurfaceId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::topology::{Body, BodyKind, Coedge, Edge, EdgeCarrier, Face, FaceLoops, Loop, LoopBoundary, LoopRing, Point, Region, Sense, Shell, Vertex};
use cadmpeg_ir::CadIr;
use std::collections::HashMap;

pub(crate) type V3 = [f64; 3];

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: V3, s: f64) -> V3 {
    a.map(|c| c * s)
}
pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub(crate) fn unit(a: V3) -> V3 {
    let l = length(a);
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        a
    }
}

fn point(p: V3) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}
fn vector(v: V3) -> Vector3 {
    Vector3::new(v[0], v[1], v[2])
}

/// The unit axis and the part of `x` square to it, which files keep to their own precision
/// only and the model wants exact.
fn frame(axis: V3, x: V3) -> (Vector3, Vector3) {
    let axis = unit(axis);
    (vector(axis), vector(unit(sub(x, scale(axis, dot(x, axis))))))
}

/// Poles (x, y, z, w) of a B-spline, multiplied through by their weight, as points and, when
/// rational, weights.
fn split(poles: &[[f64; 4]]) -> (Vec<Point3>, Option<Vec<f64>>) {
    let rational = poles.iter().any(|p| (p[3] - 1.0).abs() > 1e-12);
    (poles.iter().map(|p| Point3::new(p[0] / p[3], p[1] / p[3], p[2] / p[3])).collect(), rational.then(|| poles.iter().map(|p| p[3]).collect()))
}

/// The curve of an edge (mm).
#[derive(Clone)]
pub(crate) enum EdgeGeometry {
    Line { origin: V3, direction: V3 },
    Circle { center: V3, axis: V3, x_axis: V3, radius: f64 },
    Nurbs(Spline),
}

/// The curve of an edge with the parameters of its start and its end; the end has the
/// smaller one on an edge that runs against its curve.
pub(crate) type EdgeCurve = (EdgeGeometry, Option<[f64; 2]>);

/// The curve for the model, which wants every edge along its curve.
fn curve(geometry: EdgeGeometry, range: Option<[f64; 2]>) -> Option<(SolvedCurveGeometry, Option<[f64; 2]>)> {
    let against = range.is_some_and(|[t0, t1]| t1 < t0);
    let range = if against { range.map(|r| r.map(|t| -t)) } else { range };
    let geometry = match geometry {
        EdgeGeometry::Line { origin, direction } => {
            let mut line = LineCurve::try_new(point(origin), vector(unit(direction))).ok()?;
            if against {
                line.reverse_parameterization();
            }
            SolvedCurveGeometry::Line(line)
        }
        EdgeGeometry::Circle { center, axis, x_axis, radius } => {
            let (axis, x) = frame(axis, x_axis);
            let mut circle = CircleCurve::try_new(point(center), axis, x, radius).ok()?;
            if against {
                circle.reverse_parameterization();
            }
            SolvedCurveGeometry::Circle(circle)
        }
        EdgeGeometry::Nurbs(spline) => {
            let (points, weights) = split(&spline.poles);
            let mut nurbs = NurbsCurve::new(spline.degree as u32, spline.knots, NurbsPoles3::from_lanes(points, weights).ok()?, false).ok()?;
            if against {
                nurbs.reverse_parameterization();
            }
            SolvedCurveGeometry::Nurbs(nurbs)
        }
    };
    Some((geometry, range))
}

pub(crate) fn plane(origin: V3, normal: V3, x: V3) -> Option<SolvedSurfaceGeometry> {
    let (normal, x) = frame(normal, x);
    PlaneSurface::try_new(point(origin), normal, x).ok().map(SolvedSurfaceGeometry::Plane)
}
pub(crate) fn cylinder(origin: V3, axis: V3, x: V3, radius: f64) -> Option<SolvedSurfaceGeometry> {
    let (axis, x) = frame(axis, x);
    CylinderSurface::try_new(point(origin), axis, x, radius).ok().map(SolvedSurfaceGeometry::Cylinder)
}
/// A round cone that widens along its axis.
pub(crate) fn cone(origin: V3, axis: V3, x: V3, radius: f64, half_angle: f64) -> Option<SolvedSurfaceGeometry> {
    let (axis, x) = frame(axis, x);
    ConeSurface::try_new(point(origin), axis, x, radius, 1.0, half_angle).ok().map(SolvedSurfaceGeometry::Cone)
}
pub(crate) fn sphere(center: V3, axis: V3, x: V3, radius: f64) -> Option<SolvedSurfaceGeometry> {
    let (axis, x) = frame(axis, x);
    SphereSurface::try_new(point(center), axis, x, radius).ok().map(SolvedSurfaceGeometry::Sphere)
}
pub(crate) fn torus(center: V3, axis: V3, x: V3, major_radius: f64, minor_radius: f64) -> Option<SolvedSurfaceGeometry> {
    let (axis, x) = frame(axis, x);
    TorusSurface::try_new(point(center), axis, x, major_radius, minor_radius).ok().map(SolvedSurfaceGeometry::Torus)
}
/// A B-spline surface from its degree and knots in u and in v and a row of poles (as [`split`]
/// takes them) for every u.
pub(crate) fn nurbs_surface(u: (usize, &[f64]), v: (usize, &[f64]), rows: &[Vec<[f64; 4]>]) -> Option<SolvedSurfaceGeometry> {
    let poles: Vec<[f64; 4]> = rows.iter().flatten().copied().collect();
    let columns = rows.first().map_or(1, Vec::len).max(1);
    let (points, weights) = split(&poles);
    let grid = NurbsPoleGrid::from_lanes(points.chunks(columns).map(<[_]>::to_vec).collect(), weights.map(|w| w.chunks(columns).map(<[_]>::to_vec).collect())).ok()?;
    let axis = |(degree, knots): (usize, &[f64])| NurbsSurfaceAxis::new(degree as u32, knots.to_vec(), false);
    NurbsSurface::new(axis(u), axis(v), grid, false).ok().map(SolvedSurfaceGeometry::Nurbs)
}

/// A model of sheet bodies under construction.
pub(crate) struct Model {
    pub(crate) ir: CadIr,
}

impl Model {
    pub(crate) fn new() -> Model {
        Model { ir: CadIr::empty() }
    }

    /// `None` for a position that is not finite.
    pub(crate) fn vertex(&mut self, position: V3) -> Option<VertexId> {
        let n = self.ir.model.vertices.len();
        let (id, at) = (VertexId::compose(&identity_namespace!("model", "brep", "vertex"), n), PointId::compose(&identity_namespace!("model", "brep", "point"), n));
        self.ir.model.points.push(Point::new(at.clone(), FinitePoint3::new(point(position))?, None));
        self.ir.model.vertices.push(Vertex { id: id.clone(), point: at, tolerance: None });
        Some(id)
    }

    /// `None` for a curve the model cannot carry.
    pub(crate) fn edge(&mut self, (geometry, range): EdgeCurve, start: VertexId, end: VertexId) -> Option<EdgeId> {
        let n = self.ir.model.edges.len();
        let (id, at) = (EdgeId::compose(&identity_namespace!("model", "brep", "edge"), n), CurveId::compose(&identity_namespace!("model", "brep", "curve"), n));
        let (geometry, range) = curve(geometry, range)?;
        let carrier = EdgeCarrier::new(Some(at.clone()), range).ok()?;
        self.ir.model.curves.push(Curve { id: at, geometry: CurveGeometry::Solved(geometry), parameter_range: None, source_object: None });
        self.ir.model.edges.push(Edge { id: id.clone(), carrier, start, end, tolerance: None });
        Some(id)
    }

    /// Adds a face to the body that [`Model::body`] makes next. The rings run anticlockwise
    /// about the normal of the face, which is the one of its surface when `along`.
    pub(crate) fn face(&mut self, geometry: SolvedSurfaceGeometry, along: bool, rings: Vec<Vec<(EdgeId, Sense)>>) -> Option<()> {
        let n = self.ir.model.faces.len();
        let (id, surface) = (FaceId::compose(&identity_namespace!("model", "brep", "face"), n), SurfaceId::compose(&identity_namespace!("model", "brep", "surface"), n));
        let mut loops = Vec::new();
        for uses in rings {
            let of = LoopId::compose(&identity_namespace!("model", "brep", "loop"), self.ir.model.loops.len());
            let mut ring = Vec::new();
            for (edge, sense) in uses {
                let coedge = CoedgeId::compose(&identity_namespace!("model", "brep", "coedge"), self.ir.model.coedges.len());
                self.ir.model.coedges.push(Coedge { id: coedge.clone(), owner_loop: of.clone(), edge, radial_next: coedge.clone(), sense, pcurves: Vec::new(), use_curve: None });
                ring.push(coedge);
            }
            self.ir.model.loops.push(Loop { id: of.clone(), face: id.clone(), boundary: LoopBoundary::Ring(LoopRing::new(ring, Vec::new()).ok()?) });
            loops.push(of);
        }
        self.ir.model.surfaces.push(Surface { id: surface.clone(), geometry: SurfaceGeometry::Solved(geometry), source_object: None });
        self.ir.model.faces.push(Face {
            id,
            shell: self.shell(),
            surface,
            sense: if along { Sense::Forward } else { Sense::Reversed },
            loops: FaceLoops::unspecified(loops),
            name: None,
            color: None,
            tolerance: None,
        });
        Some(())
    }

    /// The shell of the next body.
    fn shell(&self) -> ShellId {
        ShellId::compose(&identity_namespace!("model", "brep", "shell"), self.ir.model.bodies.len())
    }

    /// Makes one sheet body of the faces added since the last one, if there are any.
    pub(crate) fn body(&mut self) {
        let (n, shell) = (self.ir.model.bodies.len(), self.shell());
        let (id, region) = (BodyId::compose(&identity_namespace!("model", "brep", "body"), n), RegionId::compose(&identity_namespace!("model", "brep", "region"), n));
        let faces = self.ir.model.faces.iter().filter(|f| f.shell == shell).map(|f| f.id.clone()).collect();
        let Ok(made) = Shell::with_faces(shell.clone(), region.clone(), faces) else { return };
        self.ir.model.shells.push(made);
        self.ir.model.regions.push(Region { id: region.clone(), body: id.clone(), shells: vec![shell] });
        self.ir.model.bodies.push(Body { id, kind: BodyKind::Sheet, regions: vec![region], transform: None, name: None, color: None, visible: None });
    }
}

/// Makes a model one that `monstertruck` converts, to be called before it does: it is stricter
/// than files are.
pub(crate) fn prepare(ir: &mut CadIr) {
    solve(ir);
    loosen(ir);
}

/// Takes the solved form of curves and surfaces that a file constructs, such as a trimmed
/// curve. `monstertruck` refuses one with a tolerance, even of 0.
fn solve(ir: &mut CadIr) {
    for curve in &mut ir.model.curves {
        if let CurveGeometry::Procedural { cache: Some(solved), .. } = &curve.geometry {
            curve.geometry = CurveGeometry::Solved(solved.clone());
        }
    }
    for surface in &mut ir.model.surfaces {
        if let SurfaceGeometry::Procedural { cache: Some(solved), .. } = &surface.geometry {
            surface.geometry = SurfaceGeometry::Solved(solved.clone());
        }
    }
}

/// How far (mm) the curve of an edge may end beside its vertices: `monstertruck` refuses the
/// whole body over 1e-6.
const ENDS: f64 = 5e-7;

/// Gives an edge whose curve ends beside its vertices, as the tolerance of a file allows,
/// vertices of its own at the ends of the curve. The mesh follows the curves.
fn loosen(ir: &mut CadIr) {
    let points: HashMap<_, _> = ir.model.points.iter().map(|p| (&p.id, p.position().get())).collect();
    let vertices: HashMap<_, _> = ir.model.vertices.iter().filter_map(|v| Some((&v.id, *points.get(&v.point)?))).collect();
    let curves: HashMap<_, _> = ir.model.curves.iter().map(|c| (&c.id, &c.geometry)).collect();
    let far = |a: Point3, b: Point3| length([a.x - b.x, a.y - b.y, a.z - b.z]) > ENDS;
    let mut loose = Vec::new();
    for (k, edge) in ir.model.edges.iter().enumerate() {
        let Some(CurveGeometry::Solved(curve)) = edge.curve().and_then(|c| curves.get(c)) else { continue };
        let range = edge.param_range().map(|r| r.get()).or_else(|| match curve {
            SolvedCurveGeometry::Nurbs(n) => nurbs_curve_parameter_domain(n).map(|r| r.endpoints()),
            _ => None,
        });
        let (Some([t0, t1]), Some(&a), Some(&b)) = (range, vertices.get(&edge.start), vertices.get(&edge.end)) else { continue };
        let at = |t| curve_point_solved(EvaluationAdmission::Standard, curve, t).ok();
        let (Some(start), Some(end)) = (at(t0), at(t1)) else { continue };
        // A closed edge is not compared.
        if far(a, b) && (far(start.get(), a) || far(end.get(), b)) {
            loose.push((k, start, end));
        }
    }
    for (k, start, end) in loose {
        let mut own = |at: FinitePoint3| {
            let n = ir.model.vertices.len();
            let (id, point) = (VertexId::compose(&identity_namespace!("loose", "brep", "vertex"), n), PointId::compose(&identity_namespace!("loose", "brep", "point"), n));
            ir.model.points.push(Point::new(point.clone(), at, None));
            ir.model.vertices.push(Vertex { id: id.clone(), point, tolerance: None });
            id
        };
        let (start, end) = (own(start), own(end));
        ir.model.edges[k].start = start;
        ir.model.edges[k].end = end;
    }
}

#[cfg(test)]
mod tests;
