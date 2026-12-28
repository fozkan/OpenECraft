//! IFC4 export: project, site, building and storey with an electric distribution
//! board per enclosure that aggregates a building element proxy per solid
//! (triangulated face set with a surface style); millimetres, z up. The GlobalIds are those of
//! the objects of the project: an element is a panel item, not its device, which can be placed
//! more than once. What has a device tag or a part gets the property set
//! `OpenECraft_Part`.

use super::*;
use openecraft_core::export3d::scene_sources;
use openecraft_core::panel::{self, PanelItem};
use openecraft_core::parts::{catalog, variant, Part};

const GUID_CHARS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// IFC GlobalId: 128 bits in 22 base-64 characters.
pub(super) fn guid(value: u128) -> String {
    let mut s = String::with_capacity(22);
    s.push(GUID_CHARS[(value >> 126) as usize] as char);
    for k in (0..21).rev() {
        s.push(GUID_CHARS[((value >> (k * 6)) & 63) as usize] as char);
    }
    s
}

/// IFC string literal: `'` doubled, `\` escaped, non-ASCII as `\X2\…\X0\`, beyond
/// 16 bits as `\X4\…\X0\`.
pub(super) fn text(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c if u32::from(c) <= 0xffff => {
                let _ = write!(out, "\\X2\\{:04X}\\X0\\", u32::from(c));
            }
            c => {
                let _ = write!(out, "\\X4\\{:08X}\\X0\\", u32::from(c));
            }
        }
    }
    out.push('\'');
    out
}

pub(super) struct Ifc<'a> {
    pub(super) out: String,
    next: usize,
    /// Seed of the GlobalIds by entity number, so that the same project gives the same ids.
    seed: u64,
    /// The project whose objects name the entities ([`Ifc::guid_of`]), when it has an ID.
    named_by: Option<&'a Project>,
    /// How often an object and role were named (a damaged file has two objects with one id).
    named: HashMap<(u64, String), usize>,
}

/// 128 bits from a hash: splitmix64 twice.
fn spread(hash: u64) -> u128 {
    let mix = |mut z: u64| {
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let a = mix(hash);
    let b = mix(a ^ 0x5851_f42d_4c95_7f2d);
    ((a as u128) << 64) | b as u128
}

impl<'a> Ifc<'a> {
    pub(super) fn new(seed: u64, named_by: Option<&'a Project>) -> Self {
        Ifc { out: String::new(), next: 1, seed, named_by: named_by.filter(|p| !p.info.id.is_empty()), named: HashMap::new() }
    }

    pub(super) fn add(&mut self, entity: &str) -> usize {
        let id = self.next;
        self.next += 1;
        let _ = writeln!(self.out, "#{id}={entity};");
        id
    }

    /// GlobalId of the entity that is added next.
    pub(super) fn guid(&self) -> String {
        guid(spread(self.seed ^ (self.next as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)))
    }

    /// GlobalId of the entity that is added next: for the `object` of the project itself
    /// (`role` empty) its GUID in the other exchange files ([`Project::guid`]), for what else
    /// belongs to it one derived from that GUID and the role. By the entity number in a
    /// project without an ID.
    pub(super) fn guid_of(&mut self, object: u64, role: &str) -> String {
        let Some(prj) = self.named_by else { return self.guid() };
        let times = self.named.entry((object, role.to_string())).or_default();
        *times += 1;
        let own = prj.guid(object);
        if role.is_empty() && *times == 1 {
            return guid(u128::from_str_radix(&own.replace('-', ""), 16).unwrap_or_default());
        }
        let name = if *times == 1 { format!("{own}/{role}") } else { format!("{own}/{role}/{times}") };
        guid(spread(name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))))
    }

    /// A property with one value as written; `unit`: its unit where the project has none of
    /// the kind.
    pub(super) fn property(&mut self, name: &str, value: &str, unit: Option<usize>) -> usize {
        let unit = unit.map_or_else(|| "$".to_string(), |u| format!("#{u}"));
        self.add(&format!("IFCPROPERTYSINGLEVALUE('{name}',$,{value},{unit})"))
    }

    /// A property set of `object` ([`Ifc::guid_of`]); `history`: the owner history or `$`.
    pub(super) fn property_set(&mut self, object: u64, history: &str, name: &str, properties: &[usize]) -> usize {
        let list = properties.iter().map(|p| format!("#{p}")).collect::<Vec<_>>().join(",");
        let guid = self.guid_of(object, name);
        self.add(&format!("IFCPROPERTYSET('{guid}',{history},'{name}',$,({list}))"))
    }

    /// Gives the property set `set` to `element`, both of `object`.
    pub(super) fn define(&mut self, object: u64, history: &str, element: usize, set: usize) {
        let guid = self.guid_of(object, "properties");
        self.add(&format!("IFCRELDEFINESBYPROPERTIES('{guid}',{history},$,$,(#{element}),#{set})"));
    }
}

/// The part data written for what is mounted: the parts of the project and the catalog
/// by number, so that an item does not search them.
struct PartData<'a> {
    prj: &'a Project,
    parts: HashMap<&'a str, &'a Part>,
}

impl<'a> PartData<'a> {
    fn of(prj: &'a Project) -> Self {
        let mut parts = HashMap::new();
        for p in prj.parts.iter().chain(catalog()) {
            parts.entry(p.number.as_str()).or_insert(p);
        }
        PartData { prj, parts }
    }

    /// The properties of what has this device tag and part number, without those the
    /// project has no value of; `item`: the panel item it is, whose cut length its weight
    /// follows (`None`: an enclosure).
    fn values(&self, tag: &str, number: &str, item: Option<&PanelItem>) -> Vec<(&'static str, String)> {
        // A device placed without a part has the first one of the device.
        let number = if number.trim().is_empty() { self.prj.devices.get(tag).and_then(|d| d.first_part()).map_or("", |r| r.number.as_str()) } else { number };
        let part = self.parts.get(number).map(|p| variant::resolve(p, &|n| self.parts.get(n).copied()));
        let part = part.as_deref();
        let description = part.map_or("", |p| p.description_in(&self.prj.languages.source));
        let of = |field: fn(&Part) -> &String| part.map_or("", |p| field(p).as_str());
        let mut values: Vec<(&str, String)> = [
            ("DeviceTag", "IFCIDENTIFIER", tag),
            ("PartNumber", "IFCIDENTIFIER", number),
            ("Manufacturer", "IFCLABEL", of(|p| &p.manufacturer)),
            ("TypeNumber", "IFCLABEL", of(|p| &p.type_number)),
            ("Description", "IFCTEXT", description),
        ]
        .into_iter()
        .filter(|(_, _, v)| !v.trim().is_empty())
        .map(|(name, kind, v)| (name, format!("{kind}({})", text(v.trim()))))
        .collect();
        if let Some(w) = part.map(|p| p.weight * item.map_or(1.0, |it| panel::pieces(part, it))).filter(|w| w.is_finite() && *w >= 0.0001) {
            values.push(("Weight", format!("IFCMASSMEASURE({})", real(w))));
        }
        values
    }
}

/// An angle in degrees as an IFC compound plane angle: degrees, minutes, seconds and
/// millionths of a second, all with its sign.
fn compound_angle(v: f64) -> String {
    let micro = (v.abs() * 3600.0 * 1e6).round() as i64;
    let sign = if v < 0.0 { -1 } else { 1 };
    let (d, m, sec, mic) = (micro / 3_600_000_000, micro / 60_000_000 % 60, micro / 1_000_000 % 60, micro % 1_000_000);
    format!("({},{},{},{})", sign * d, sign * m, sign * sec, sign * mic)
}

/// The scene as IFC4 (STEP physical file).
pub fn ifc(prj: &Project, file_name: &str) -> String {
    let name = if prj.info.name.is_empty() { "Panel layout" } else { &prj.info.name };
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let mut f = Ifc::new(seed, Some(prj));
    let origin = f.add("IFCCARTESIANPOINT((0.,0.,0.))");
    let world = f.add(&format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"));
    let ctx = f.add(&format!("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{world},$)"));
    let body = f.add(&format!("IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{ctx},$,.MODEL_VIEW.,$)"));
    let length = f.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)");
    let angle = f.add("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)");
    let units = f.add(&format!("IFCUNITASSIGNMENT((#{length},#{angle}))"));
    let guid = f.guid_of(0, "");
    let project = f.add(&format!("IFCPROJECT('{guid}',$,{},$,$,$,$,(#{ctx}),#{units})", text(name)));
    let mut placement = f.add(&format!("IFCLOCALPLACEMENT($,#{world})"));
    // The plot: its name, where it lies (WGS 84) and its height above sea level.
    let plot = &prj.layout.plot;
    let site_name = if plot.name.is_empty() { text("Site") } else { text(&plot.name) };
    let r = plot.reference.as_ref();
    let deg = |v: Option<f64>| v.map_or_else(|| "$".to_string(), compound_angle);
    let (lat, lon) = (deg(r.and_then(|r| r.latitude)), deg(r.and_then(|r| r.longitude)));
    let elevation = r.map_or_else(|| "$".to_string(), |r| format!("{:.1}", (r.height * 1000.0 - f64::from(r.y))));
    let guid = f.guid_of(0, "site");
    let site = f.add(&format!("IFCSITE('{guid}',$,{site_name},$,$,#{placement},$,$,.ELEMENT.,{lat},{lon},{elevation},$,$)"));
    placement = f.add(&format!("IFCLOCALPLACEMENT(#{placement},#{world})"));
    let guid = f.guid_of(0, "building");
    let building = f.add(&format!("IFCBUILDING('{guid}',$,'Building',$,$,#{placement},$,$,.ELEMENT.,$,$,$)"));
    placement = f.add(&format!("IFCLOCALPLACEMENT(#{placement},#{world})"));
    let guid = f.guid_of(0, "storey");
    let storey = f.add(&format!("IFCBUILDINGSTOREY('{guid}',$,'Storey',$,$,#{placement},$,$,.ELEMENT.,0.)"));
    for (whole, part, role) in [(project, site, "parts"), (site, building, "site parts"), (building, storey, "building parts")] {
        let guid = f.guid_of(0, role);
        f.add(&format!("IFCRELAGGREGATES('{guid}',$,$,$,#{whole},(#{part}))"));
    }
    let mut styles: HashMap<([u8; 3], bool), usize> = HashMap::new();
    let mut boards = Vec::new();
    // What has part data: the element, its object, device tag, part number and panel item.
    let mut described: Vec<(usize, u64, &str, &str, Option<&PanelItem>)> = Vec::new();
    for ((es, from), e) in scene_sources(prj).into_iter().zip(&prj.layout.enclosures) {
        let board_placement = f.add(&format!("IFCLOCALPLACEMENT(#{placement},#{world})"));
        let guid = f.guid_of(e.id, "");
        let board = f.add(&format!("IFCELECTRICDISTRIBUTIONBOARD('{guid}',$,{},$,$,#{board_placement},$,$,.DISTRIBUTIONBOARD.)", text(&es.name)));
        boards.push(board);
        described.push((board, e.id, &e.device_tag, &e.part, None));
        let mut items: HashMap<u64, &PanelItem> = e.items.iter().map(|i| (i.id, i)).collect();
        let mut parts = Vec::new();
        for (solid, from) in es.solids.iter().zip(&from).filter(|(s, _)| !s.triangles.is_empty()) {
            let mut index: HashMap<[i64; 3], usize> = HashMap::new();
            let mut points: Vec<String> = Vec::new();
            let mut faces: Vec<String> = Vec::new();
            for t in z_up(&es, solid).iter().filter(|t| normal(t).is_some()) {
                let ids = t.map(|v| {
                    *index.entry(v.map(|c| (c * 1000.0).round() as i64)).or_insert_with(|| {
                        points.push(format!("({},{},{})", real(v[0]), real(v[1]), real(v[2])));
                        points.len()
                    })
                });
                if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
                    faces.push(format!("({},{},{})", ids[0], ids[1], ids[2]));
                }
            }
            if faces.is_empty() {
                continue;
            }
            let list = f.add(&format!("IFCCARTESIANPOINTLIST3D(({}))", points.join(",")));
            let set = f.add(&format!("IFCTRIANGULATEDFACESET(#{list},$,$,({}),$)", faces.join(",")));
            let style = match styles.get(&(solid.color, solid.transparent)) {
                Some(&s) => s,
                None => {
                    let [r, g, b] = solid.color.map(|c| real(c as f32 / 255.0));
                    let rgb = f.add(&format!("IFCCOLOURRGB($,{r},{g},{b})"));
                    let transparency = if solid.transparent { "0.75" } else { "0." };
                    let rendering = f.add(&format!("IFCSURFACESTYLERENDERING(#{rgb},{transparency},$,$,$,$,$,$,.NOTDEFINED.)"));
                    let s = f.add(&format!("IFCSURFACESTYLE($,.BOTH.,(#{rendering}))"));
                    styles.insert((solid.color, solid.transparent), s);
                    s
                }
            };
            f.add(&format!("IFCSTYLEDITEM(#{set},(#{style}),$)"));
            let rep = f.add(&format!("IFCSHAPEREPRESENTATION(#{body},'Body','Tessellation',(#{set}))"));
            let shape = f.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
            let part_placement = f.add(&format!("IFCLOCALPLACEMENT(#{board_placement},#{world})"));
            let (guid, name) = (f.guid_of(from.object, &from.role), text(&solid.name));
            parts.push(f.add(&format!("IFCBUILDINGELEMENTPROXY('{guid}',$,{name},$,$,#{part_placement},#{shape},{name},.NOTDEFINED.)")));
            // Once per item, so that its weight counts once: not at the holders of a busbar.
            if let Some(it) = from.item.and_then(|id| items.remove(&id)) {
                described.extend(parts.last().map(|&element| (element, it.id, it.tag.as_str(), it.part.as_str(), Some(it))));
            }
        }
        if !parts.is_empty() {
            let list = parts.iter().map(|p| format!("#{p}")).collect::<Vec<_>>().join(",");
            let guid = f.guid_of(e.id, "parts");
            f.add(&format!("IFCRELAGGREGATES('{guid}',$,$,$,#{board},({list}))"));
        }
    }
    if !boards.is_empty() {
        let list = boards.iter().map(|p| format!("#{p}")).collect::<Vec<_>>().join(",");
        let guid = f.guid_of(0, "storey content");
        f.add(&format!("IFCRELCONTAINEDINSPATIALSTRUCTURE('{guid}',$,$,$,({list}),#{storey})"));
    }
    // At the end: the entities before keep their numbers, which name them in a project without an ID.
    let data = PartData::of(prj);
    let mut kg = None;
    for (element, object, tag, part, item) in described {
        let mut set = Vec::new();
        for (name, value) in data.values(tag, part, item) {
            let unit = (name == "Weight").then(|| *kg.get_or_insert_with(|| f.add("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)")));
            set.push(f.property(name, &value, unit));
        }
        if !set.is_empty() {
            let set = f.property_set(object, "$", "OpenECraft_Part", &set);
            f.define(object, "$", element, set);
        }
    }
    let mut out = String::from("ISO-10303-21;\nHEADER;\n");
    out.push_str("FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\n");
    let _ = writeln!(out, "FILE_NAME({},{},(''),(''),'OpenECraft','OpenECraft','');", text(file_name), text(&prj.info.date));
    out.push_str("FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n");
    out.push_str(&f.out);
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}
