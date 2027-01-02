//! Fastening systems of the panel items: how an item is fixed to its face decides the
//! holes the NC data gets (tap drill, clearance or rivet nut hole, weld studs, none)
//! and the hardware in the bill of materials.

use super::{Face, ItemKind, PanelItem};
use crate::model::Project;
use crate::parts::mechanics::{nut_number, rivet_nut_number, rivet_number, rivet_size, screw_number, thread, washer_number};
use crate::parts::Part;
pub use crate::model::panel::Fastening;

/// Screws, nuts, washers and rivet nuts of all fixing points of the layout:
/// (part number, count, enclosures).
pub fn fastening_material(prj: &Project) -> Vec<(String, u32, Vec<String>)> {
    let mut out: Vec<(String, u32, Vec<String>)> = Vec::new();
    for e in &prj.layout.enclosures {
        // Every sheet once: a mounting plane with the holes of both of its sides.
        for face in Face::ALL.into_iter().chain(e.planes.iter().map(|pl| Face::Plane(pl.id, 0))) {
            for h in crate::production::fixing_points(e, prj, face) {
                for (part, n) in h.fastening.hardware(&h.thread_size) {
                    match out.iter_mut().find(|x| x.0 == part) {
                        Some(x) => {
                            x.1 += n;
                            if !x.2.contains(&e.name) {
                                x.2.push(e.name.clone());
                            }
                        }
                        None => out.push((part, n, vec![e.name.clone()])),
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| crate::model::natural_cmp(&a.0, &b.0));
    out
}

/// Behaviour of [`Fastening`] that needs more than the model.
pub trait FasteningExt {
    /// The fastening actually used: the item's own, the part data `Fastening`, or by
    /// kind and face: devices on rails and on the door clip on, door ducts are glued,
    /// everything else is screwed into tapped holes on the plate and through clearance
    /// holes in the thin sheet of the walls and the door. A mounting rail is always
    /// screwed or riveted ([`Fastening::fixes`]): a clip or glue chosen for it is left
    /// out.
    fn resolve(it: &PanelItem, part: Option<&Part>) -> Fastening;

    /// Diameter of the hole for a thread ("M5"): tap drill, clearance hole (ISO 273
    /// medium), rivet nut hole; the stud's nominal diameter for studs.
    fn hole_diameter(self, thread_spec: &str) -> Option<f32>;

    /// Hardware per fixing point: (part number, count).
    fn hardware(self, thread_spec: &str) -> Vec<(String, u32)>;
}

impl FasteningExt for Fastening {
    fn resolve(it: &PanelItem, part: Option<&Part>) -> Fastening {
        let fits = |f: Fastening| f != Fastening::Auto && (it.kind != ItemKind::Rail || f.fixes());
        if fits(it.fastening) {
            return it.fastening;
        }
        if let Some(f) = part.and_then(|p| p.data_value("Fastening")).and_then(|v| Fastening::from_key(&v)).filter(|f| fits(*f)) {
            return f;
        }
        match (it.kind, it.face) {
            (ItemKind::Cutout, _) => Fastening::Clip,
            (ItemKind::Device, Face::Plate | Face::Plane(..)) if it.seated_on_rail || it.z > 0.01 => Fastening::Clip,
            (ItemKind::Device, Face::Door) => Fastening::Clip,
            (ItemKind::Duct, Face::Door) => Fastening::Adhesive,
            (_, Face::Plate | Face::Plane(..)) => Fastening::Tapped,
            _ => Fastening::Through,
        }
    }

    fn hole_diameter(self, thread_spec: &str) -> Option<f32> {
        let nominal: f32 = thread(thread_spec)?[1..].parse().ok()?;
        Some(match self {
            Fastening::Through => match nominal as u32 {
                3 => 3.4,
                4 => 4.5,
                5 => 5.5,
                6 => 6.6,
                8 => 9.0,
                _ => nominal * 1.1,
            },
            Fastening::RivetNut => match nominal as u32 {
                3 => 5.0,
                4 => 6.0,
                5 => 7.0,
                6 => 9.0,
                8 => 11.0,
                _ => nominal * 1.4,
            },
            Fastening::Stud => nominal,
            Fastening::Rivet => rivet_size(thread(thread_spec)?)?.2,
            _ => crate::production::drill_diameter(thread_spec)?,
        })
    }

    fn hardware(self, thread_spec: &str) -> Vec<(String, u32)> {
        let Some(t) = thread(thread_spec) else { return Vec::new() };
        match self {
            Fastening::Tapped => vec![(screw_number(t), 1)],
            Fastening::Through => vec![(screw_number(t), 1), (nut_number(t), 1), (washer_number(t), 2)],
            Fastening::RivetNut => vec![(rivet_nut_number(t), 1), (screw_number(t), 1)],
            Fastening::Stud => vec![(nut_number(t), 1), (washer_number(t), 1)],
            Fastening::Rivet => rivet_number(t).map(|r| vec![(r, 1)]).unwrap_or_default(),
            _ => Vec::new(),
        }
    }
}
