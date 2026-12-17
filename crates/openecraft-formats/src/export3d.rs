//! 3D export of the panel layout for MCAD / PLM / BIM: the scene of `openecraft_core::export3d`
//! as glTF 2.0 (JSON with embedded buffer, metres, y up) and – in millimetres, z up – as
//! STEP AP214 (faceted solids with colours), IGES 5.3 (manifold solid B-rep objects with
//! planar faces), IFC4 (distribution boards with triangulated elements), JT (tri-strip
//! meshes) and – in metres – Parasolid XT (faceted solid bodies).

mod ifc;
mod ifc_rooms;
mod iges;
mod planar;

pub use ifc::ifc;
pub use ifc_rooms::rooms_ifc;
pub use iges::iges;

use openecraft_core::export3d::{scene, EnclosureScene, Solid};
use openecraft_core::analysis::Analysis;
use openecraft_harness_formats::harness_export::scenes as harness_scenes;
use openecraft_core::model::Project;
use openecraft_core::parts::vec3::{cross, norm, sub};
use std::collections::HashMap;
use std::fmt::Write;

type Tri = [[f32; 3]; 3];

/// The triangles of a solid in exchange coordinates: view (x right, y up, z to the
/// door) to z up – (x, -z, y) – plus the enclosure offset.
fn z_up(es: &EnclosureScene, solid: &Solid) -> Vec<Tri> {
    solid.triangles.iter().map(|t| t.map(|v| z_up_point(es, v))).collect()
}

fn z_up_point(es: &EnclosureScene, v: [f32; 3]) -> [f32; 3] {
    [v[0] + es.offset[0], -(v[2] + es.offset[2]), v[1] + es.offset[1]]
}

/// Unit normal of a triangle; `None` if it is degenerate.
fn normal(t: &Tri) -> Option<[f32; 3]> {
    let n = norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
    (!n.iter().all(|c| c.abs() < 1e-9) && !n.iter().any(|c| c.is_nan())).then_some(n)
}

/// The scene as JT: a group per enclosure with a tri-strip set shape per solid.
pub fn jt(prj: &Project) -> Vec<u8> {
    jt_of(if prj.info.name.is_empty() { "Panel layout" } else { &prj.info.name }, &scene(prj))
}

/// Scenes as JT: a group per scene with a tri-strip set shape per solid.
pub fn jt_of(title: &str, scenes: &[EnclosureScene]) -> Vec<u8> {
    let tris: Vec<Vec<Vec<Tri>>> = scenes.iter().map(|es| es.solids.iter().map(|s| z_up(es, s)).collect()).collect();
    let groups: Vec<openecraft_jt::Group> = scenes
        .iter()
        .zip(&tris)
        .map(|(es, tris)| openecraft_jt::Group {
            name: &es.name,
            bodies: es.solids.iter().zip(tris).map(|(s, t)| openecraft_jt::Body { name: &s.name, color: s.color, transparent: s.transparent, triangles: t }).collect(),
        })
        .collect();
    openecraft_jt::write_jt(title, &groups)
}

/// The scene as Parasolid XT text (`.x_t`): every closed part of a solid a faceted
/// solid body, in metres, z up (see `openecraft_xt`).
pub fn parasolid(prj: &Project) -> String {
    let scenes = scene(prj);
    let tris: Vec<Vec<Tri>> = scenes.iter().flat_map(|es| es.solids.iter().map(|s| z_up(es, s))).collect();
    let meshes: Vec<&[Tri]> = tris.iter().map(Vec::as_slice).collect();
    openecraft_xt::write_xt(&meshes)
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// The scene as glTF 2.0 (JSON, buffer embedded as data URI): a node per enclosure
/// with a child node and mesh per solid (a primitive per colour of the solid), flat
/// normals, one material per colour.
pub fn gltf(prj: &Project) -> String {
    gltf_of(&prj.info.name, &scene(prj))
}

/// Scenes as glTF 2.0: a node per scene with a child node and mesh per solid.
pub fn gltf_of(title: &str, scenes: &[EnclosureScene]) -> String {
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut meshes, mut nodes, mut materials) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut material_of: HashMap<([u8; 3], bool), usize> = HashMap::new();
    let mut roots = Vec::new();
    for es in scenes {
        let mut children = Vec::new();
        for s in es.solids.iter().filter(|s| !s.triangles.is_empty()) {
            // A primitive per colour of the solid, each with its material.
            let mut primitives = Vec::new();
            for (color, tris) in s.by_color() {
                let mut pos: Vec<f32> = Vec::with_capacity(tris.len() * 9);
                let mut nrm: Vec<f32> = Vec::with_capacity(tris.len() * 9);
                let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
                for t in &tris {
                    let n = norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                    for v in t {
                        let m = v.map(|c| c / 1000.0);
                        for k in 0..3 {
                            min[k] = min[k].min(m[k]);
                            max[k] = max[k].max(m[k]);
                        }
                        pos.extend(m);
                        nrm.extend(n);
                    }
                }
                let count = tris.len() * 3;
                for (data, with_bounds) in [(&pos, true), (&nrm, false)] {
                    let offset = bin.len();
                    bin.extend(data.iter().flat_map(|f| f.to_le_bytes()));
                    views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34962}}"#, data.len() * 4));
                    let bounds = if with_bounds { format!(r#","min":[{},{},{}],"max":[{},{},{}]"#, min[0], min[1], min[2], max[0], max[1], max[2]) } else { String::new() };
                    accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{count},"type":"VEC3"{bounds}}}"#, views.len() - 1));
                }
                let material = *material_of.entry((color, s.transparent)).or_insert_with(|| {
                    let [r, g, b] = color.map(|c| c as f32 / 255.0);
                    let (alpha, mode) = if s.transparent { (0.25, r#","alphaMode":"BLEND","doubleSided":true"#) } else { (1.0, "") };
                    materials.push(format!(r#"{{"pbrMetallicRoughness":{{"baseColorFactor":[{r:.4},{g:.4},{b:.4},{alpha}],"metallicFactor":0.1,"roughnessFactor":0.7}}{mode}}}"#));
                    materials.len() - 1
                });
                let a = accessors.len();
                primitives.push(format!(r#"{{"attributes":{{"POSITION":{},"NORMAL":{}}},"material":{material}}}"#, a - 2, a - 1));
            }
            meshes.push(format!(r#"{{"name":{},"primitives":[{}]}}"#, json_str(&s.name), primitives.join(",")));
            nodes.push(format!(r#"{{"name":{},"mesh":{}}}"#, json_str(&s.name), meshes.len() - 1));
            children.push(nodes.len() - 1);
        }
        let [x, y, z] = es.offset.map(|c| c / 1000.0);
        let list = children.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
        nodes.push(format!(r#"{{"name":{},"translation":[{x},{y},{z}],"children":[{list}]}}"#, json_str(&es.name)));
        roots.push(nodes.len() - 1);
    }
    let roots = roots.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(",");
    let mut out = String::from("{");
    let _ = write!(out, r#""asset":{{"version":"2.0","generator":"OpenECraft"}},"scene":0,"scenes":[{{"name":{},"nodes":[{roots}]}}],"#, json_str(title));
    let _ = write!(out, r#""nodes":[{}],"meshes":[{}],"materials":[{}],"#, nodes.join(","), meshes.join(","), materials.join(","));
    let _ = write!(out, r#""accessors":[{}],"bufferViews":[{}],"#, accessors.join(","), views.join(","));
    let _ = write!(out, r#""buffers":[{{"byteLength":{},"uri":"data:application/octet-stream;base64,{}"}}]}}"#, bin.len(), openecraft_core::document::base64_encode(&bin));
    out
}

/// STEP real: always with a decimal point (`12.`, `0.5`).
fn real(v: f32) -> String {
    let v = if v.abs() < 1e-6 { 0.0 } else { v };
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0');
    s.to_string()
}

fn step_text(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() && c != '\'' && c != '\\' { c } else { '_' }).collect()
}

struct Step {
    out: String,
    next: usize,
}

impl Step {
    fn add(&mut self, entity: &str) -> usize {
        let id = self.next;
        self.next += 1;
        let _ = writeln!(self.out, "#{id}={entity};");
        id
    }
}

/// The scene as STEP AP214: one product with a faceted solid per item (planar
/// triangles), coloured; millimetres, x right, y into the enclosure, z up.
pub fn step(prj: &Project, file_name: &str) -> String {
    let name = if prj.info.name.is_empty() { "Panel layout" } else { &prj.info.name };
    let scenes = scene(prj);
    let bodies: Vec<StepBody> = scenes
        .iter()
        .flat_map(|es| es.solids.iter().map(move |solid| (es, solid)))
        .map(|(es, solid)| StepBody { name: &solid.name, color: solid.color, triangles: z_up(es, solid), colors: &solid.colors })
        .collect();
    step_of(name, "OpenECraft panel layout", file_name, &prj.info.date, &bodies)
}

/// The 3D model of a part as STEP AP214: one product with a faceted solid painted in
/// the colours of its triangles, in the coordinates of the model (millimetres), so
/// that reading the file back gives the same model.
pub fn part_step(part: &openecraft_core::parts::Part, mesh: &openecraft_core::parts::Mesh3d, file_name: &str) -> String {
    let triangles: Vec<Tri> = mesh.triangles.iter().map(|t| t.map(|i| mesh.vertices[i as usize])).collect();
    let colors: Vec<[u8; 3]> = (0..triangles.len()).map(|i| mesh.colors.get(i).copied().unwrap_or(openecraft_core::parts::UNPAINTED)).collect();
    let mut count: HashMap<[u8; 3], usize> = HashMap::new();
    for c in &colors {
        *count.entry(*c).or_default() += 1;
    }
    // The solid gets the colour of most of its triangles, the other faces their own.
    let color = count.into_iter().max_by_key(|&(c, n)| (n, std::cmp::Reverse(c))).map_or(openecraft_core::parts::UNPAINTED, |(c, _)| c);
    let body = StepBody { name: &part.number, color, triangles, colors: &colors };
    let description = if part.description.is_empty() { "OpenECraft part model" } else { &part.description };
    step_of(&part.number, description, file_name, "", &[body])
}

/// A solid to write to STEP: triangles in millimetres, z up, and the colour of each
/// (`color` for those past the end of `colors`).
struct StepBody<'a> {
    name: &'a str,
    color: [u8; 3],
    triangles: Vec<Tri>,
    colors: &'a [[u8; 3]],
}

/// Solids as STEP AP214: one product with a faceted solid per body, styled with the
/// body's colour; faces of another colour are styled on their own.
fn step_of(name: &str, description: &str, file_name: &str, date: &str, bodies: &[StepBody]) -> String {
    let name = step_text(name);
    let mut s = Step { out: String::new(), next: 1 };
    let ctx = s.add("APPLICATION_CONTEXT('automotive design')");
    s.add(&format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{ctx})"));
    let pctx = s.add(&format!("PRODUCT_CONTEXT('',#{ctx},'mechanical')"));
    let product = s.add(&format!("PRODUCT('{name}','{name}','{}',(#{pctx}))", step_text(description)));
    s.add(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
    let pdf = s.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let pdc = s.add(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{ctx},'design')"));
    let pd = s.add(&format!("PRODUCT_DEFINITION('design','',#{pdf},#{pdc})"));
    let pds = s.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    let length = s.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let angle = s.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let solid_angle = s.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let unc = s.add(&format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-03),#{length},'distance_accuracy_value','')"));
    let gctx = s.add(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid_angle}))REPRESENTATION_CONTEXT('',''))"
    ));
    let origin = s.add("CARTESIAN_POINT('',(0.,0.,0.))");
    let z = s.add("DIRECTION('',(0.,0.,1.))");
    let x = s.add("DIRECTION('',(1.,0.,0.))");
    let placement = s.add(&format!("AXIS2_PLACEMENT_3D('',#{origin},#{z},#{x})"));
    let mut items = vec![placement];
    let mut styled = Vec::new();
    let mut styles: HashMap<[u8; 3], usize> = HashMap::new();
    let mut style = |s: &mut Step, color: [u8; 3]| match styles.get(&color) {
        Some(&st) => st,
        None => {
            let [r, g, b] = color.map(|c| real(c as f32 / 255.0));
            let rgb = s.add(&format!("COLOUR_RGB('',{r},{g},{b})"));
            let fill_colour = s.add(&format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
            let fill = s.add(&format!("FILL_AREA_STYLE('',(#{fill_colour}))"));
            let area = s.add(&format!("SURFACE_STYLE_FILL_AREA(#{fill})"));
            let side = s.add(&format!("SURFACE_SIDE_STYLE('',(#{area}))"));
            let usage = s.add(&format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
            let st = s.add(&format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
            styles.insert(color, st);
            st
        }
    };
    let (mut solids, mut surfaces) = (0, 0);
    for body in bodies {
        let mesh = planar::planar_faces(&body.triangles, |i| body.colors.get(i).copied().unwrap_or(body.color));
        let p = &mesh.points;
        let mut painted = Vec::new();
        let mut open = Vec::new();
        for shell in &mesh.shells {
            // Vertices and edge curves of this shell, shared by the faces that meet there
            // but not with another solid touching it.
            let mut vertices: HashMap<usize, (usize, usize)> = HashMap::new();
            let mut vertex = |s: &mut Step, i: usize| {
                *vertices.entry(i).or_insert_with(|| {
                    let v = p[i];
                    let point = s.add(&format!("CARTESIAN_POINT('',({},{},{}))", real(v[0]), real(v[1]), real(v[2])));
                    (point, s.add(&format!("VERTEX_POINT('',#{point})")))
                })
            };
            let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
            let mut faces = Vec::with_capacity(shell.faces.len());
            for face in &shell.faces {
                let mut bounds = Vec::with_capacity(face.loops.len());
                for (k, lp) in face.loops.iter().enumerate() {
                    let mut oriented = Vec::with_capacity(lp.len());
                    for (i, &a) in lp.iter().enumerate() {
                        let b = lp[(i + 1) % lp.len()];
                        let (lo, hi) = (a.min(b), a.max(b));
                        let edge = match edges.get(&(lo, hi)) {
                            Some(&e) => e,
                            None => {
                                let (start, end) = (vertex(&mut s, lo), vertex(&mut s, hi));
                                let d = sub(p[hi], p[lo]);
                                let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                                let d = norm(d);
                                let dir = s.add(&format!("DIRECTION('',({},{},{}))", real(d[0]), real(d[1]), real(d[2])));
                                let vector = s.add(&format!("VECTOR('',#{dir},{})", real(length)));
                                let line = s.add(&format!("LINE('',#{},#{vector})", start.0));
                                let e = s.add(&format!("EDGE_CURVE('',#{},#{},#{line},.T.)", start.1, end.1));
                                edges.insert((lo, hi), e);
                                e
                            }
                        };
                        oriented.push(s.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{})", if a == lo { ".T." } else { ".F." })));
                    }
                    let list = oriented.iter().map(|e| format!("#{e}")).collect::<Vec<_>>().join(",");
                    let edge_loop = s.add(&format!("EDGE_LOOP('',({list}))"));
                    let kind = if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
                    bounds.push(s.add(&format!("{kind}('',#{edge_loop},.T.)")));
                }
                let n = face.normal;
                let normal = s.add(&format!("DIRECTION('',({},{},{}))", real(n[0]), real(n[1]), real(n[2])));
                // A reference direction in the plane: the first edge of the outer loop.
                let lp = &face.loops[0];
                let r = norm(sub(p[lp[1]], p[lp[0]]));
                let refd = s.add(&format!("DIRECTION('',({},{},{}))", real(r[0]), real(r[1]), real(r[2])));
                let origin = vertex(&mut s, lp[0]).0;
                let ax = s.add(&format!("AXIS2_PLACEMENT_3D('',#{origin},#{normal},#{refd})"));
                let plane = s.add(&format!("PLANE('',#{ax})"));
                let list = bounds.iter().map(|b| format!("#{b}")).collect::<Vec<_>>().join(",");
                let face_id = s.add(&format!("ADVANCED_FACE('',({list}),#{plane},.T.)"));
                faces.push(face_id);
                if face.color != body.color {
                    painted.push((face_id, face.color));
                }
            }
            let list = faces.iter().map(|f| format!("#{f}")).collect::<Vec<_>>().join(",");
            if shell.closed {
                solids += 1;
                let closed = s.add(&format!("CLOSED_SHELL('',({list}))"));
                let brep = s.add(&format!("MANIFOLD_SOLID_BREP('{}',#{closed})", step_text(body.name)));
                items.push(brep);
                painted.push((brep, body.color));
            } else {
                open.push(s.add(&format!("OPEN_SHELL('',({list}))")));
            }
        }
        if !open.is_empty() {
            surfaces += 1;
            let list = open.iter().map(|f| format!("#{f}")).collect::<Vec<_>>().join(",");
            let model = s.add(&format!("SHELL_BASED_SURFACE_MODEL('{}',({list}))", step_text(body.name)));
            items.push(model);
            painted.push((model, body.color));
        }
        for (item, color) in painted {
            let st = style(&mut s, color);
            styled.push(s.add(&format!("STYLED_ITEM('color',(#{st}),#{item})")));
        }
    }
    let list = items.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",");
    // Solids alone are an advanced B-rep, surface models alone a manifold surface model.
    let kind = match (solids, surfaces) {
        (_, 0) => "ADVANCED_BREP_SHAPE_REPRESENTATION",
        (0, _) => "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
        _ => "SHAPE_REPRESENTATION",
    };
    let rep = s.add(&format!("{kind}('',({list}),#{gctx})"));
    s.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    if !styled.is_empty() {
        let list = styled.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",");
        s.add(&format!("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({list}),#{gctx})"));
    }
    let mut out = String::from("ISO-10303-21;\nHEADER;\n");
    let _ = writeln!(out, "FILE_DESCRIPTION(('{}'),'2;1');", step_text(description));
    let _ = writeln!(out, "FILE_NAME('{}','{}',(''),(''),'OpenECraft','OpenECraft','');", step_text(file_name), step_text(date));
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
    out.push_str(&s.out);
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

/// The harnesses in 3D as glTF.
pub fn harness_gltf(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<String, String> {
    Ok(gltf_of(&prj.info.name, &harness_scenes(prj, an, tag)?))
}

/// The harnesses in 3D as JT.
pub fn harness_jt(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Vec<u8>, String> {
    Ok(jt_of(if prj.info.name.is_empty() { "Harnesses" } else { &prj.info.name }, &harness_scenes(prj, an, tag)?))
}

/// The harnesses in 3D as a SolidCraft design.
pub fn harness_solidcraft(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Vec<u8>, String> {
    Ok(solidcraft_of(if prj.info.name.is_empty() { "Harnesses" } else { &prj.info.name }, &harness_scenes(prj, an, tag)?))
}

/// The scene as a SolidCraft design (`.sc`): a component per enclosure with a mesh
/// body per solid (per colour of a painted solid), z up.
pub fn solidcraft(prj: &Project) -> Vec<u8> {
    solidcraft_of(if prj.info.name.is_empty() { "Panel layout" } else { &prj.info.name }, &scene(prj))
}

/// Scenes as a SolidCraft design: a component per scene with a mesh body per solid.
pub fn solidcraft_of(title: &str, scenes: &[EnclosureScene]) -> Vec<u8> {
    // Per scene: each solid once per colour, with those triangles.
    type Part<'a> = (&'a Solid, [u8; 3], Vec<Tri>);
    let parts: Vec<Vec<Part>> = scenes
        .iter()
        .map(|es| {
            es.solids
                .iter()
                .flat_map(|s| s.by_color().into_iter().map(move |(color, tris)| (s, color, tris.iter().map(|t| t.map(|v| z_up_point(es, v))).collect())))
                .collect()
        })
        .collect();
    let groups: Vec<openecraft_core::solidcraft::Group> = scenes
        .iter()
        .zip(&parts)
        .map(|(es, parts)| openecraft_core::solidcraft::Group {
            name: &es.name,
            bodies: parts.iter().map(|(s, color, tris)| openecraft_core::solidcraft::MeshBody { name: &s.name, color: *color, transparent: s.transparent, triangles: tris }).collect(),
        })
        .collect();
    openecraft_core::solidcraft::write(title, &groups)
}

#[cfg(test)]
mod tests;
