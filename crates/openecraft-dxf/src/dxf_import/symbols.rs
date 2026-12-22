//! Blocks of a DXF drawing as symbols: each block that the drawing inserts becomes a
//! user symbol, each INSERT a placed symbol, and its attributes (ATTRIB) the device tag
//! and properties of that symbol, as a mapping says.

use super::*;
use crate::symbols::Func;
use crate::model::symlib::UserSymbol;
use openecraft_i18n::tr_fmt;

/// What an attribute of a block reference sets.
#[derive(Clone, Debug, PartialEq)]
pub enum AttTarget {
    Tag,
    FunctionText,
    Label,
    /// Article number of the device.
    Part,
    /// A property of the device, e.g. `device.technical`.
    Device(String),
}

/// Attribute names (upper case) and what they set. Attributes without an entry stay
/// texts on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct AttMap(pub Vec<(String, AttTarget)>);

impl Default for AttMap {
    fn default() -> Self {
        let rows: [(&[&str], AttTarget); 5] = [
            (&["TAG", "NAME", "DEVICE", "DESIGNATION", "BMK"], AttTarget::Tag),
            (&["DESC", "DESCRIPTION", "FUNCTION", "FUNCTION_TEXT", "FUNKTIONSTEXT"], AttTarget::FunctionText),
            (&["LABEL", "TERMINAL", "PIN"], AttTarget::Label),
            (&["PART", "PARTNO", "PART_NUMBER", "ARTICLE", "ORDER_NO"], AttTarget::Part),
            (&["RATING", "VALUE", "TECHNICAL", "DATA"], AttTarget::Device("device.technical".into())),
        ];
        AttMap(rows.into_iter().flat_map(|(names, t)| names.iter().map(move |n| (n.to_string(), t.clone()))).collect())
    }
}

impl AttMap {
    /// `NAME=tag,DESC=function_text,PN=part,RATING=device.technical`; `label` is the
    /// fourth target, any other `device.…` key a device property.
    pub fn parse(text: &str) -> Result<AttMap, String> {
        let mut rows = Vec::new();
        for item in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (name, target) = item.split_once('=').ok_or_else(|| tr_fmt!("Attribute mapping needs NAME=target, got {}", item))?;
            let target = match target.trim() {
                "tag" => AttTarget::Tag,
                "function_text" => AttTarget::FunctionText,
                "label" => AttTarget::Label,
                "part" => AttTarget::Part,
                key if key.starts_with("device.") => AttTarget::Device(key.to_string()),
                other => return Err(tr_fmt!("Unknown attribute target: {} (tag, function_text, label, part or device.<property>)", other)),
            };
            rows.push((name.trim().to_ascii_uppercase(), target));
        }
        Ok(AttMap(rows))
    }

    fn target(&self, name: &str) -> Option<&AttTarget> {
        let name = name.to_ascii_uppercase();
        self.0.iter().find(|(n, _)| *n == name).map(|x| &x.1)
    }
}

/// A block reference that becomes a placed symbol.
pub(super) struct Insert {
    pub ent: Entity,
    pub name: String,
    pub at: P,
    pub rot: u8,
    pub attrs: Vec<(AttTarget, String)>,
}

/// Takes the references of blocks out of the entities. Scaled or mirrored references,
/// those not turned by quarter turns and anonymous blocks stay graphics.
pub(super) fn split(d: &Drawing, map: &AttMap) -> (Vec<Entity>, Vec<Insert>) {
    let (mut rest, mut inserts) = (Vec::new(), Vec::new());
    let mut k = 0;
    while k < d.entities.len() {
        let e = &d.entities[k];
        k += 1;
        let name = get(e, 2).unwrap_or_default();
        let turns = num(e, 50, 0.0) / 90.0;
        let fits = e[0].1 == "INSERT"
            && d.blocks.contains_key(name)
            && !openecraft_core::dxf::LOGIC_BLOCKS.contains(&name)
            && !name.starts_with('*')
            && num(e, 41, 1.0) == 1.0
            && num(e, 42, 1.0) == 1.0
            && (turns - turns.round()).abs() < 1e-3;
        if !fits {
            rest.push(e.clone());
            continue;
        }
        let mut attrs = Vec::new();
        while k < d.entities.len() && matches!(d.entities[k][0].1.as_str(), "ATTRIB" | "SEQEND") {
            let a = &d.entities[k];
            k += 1;
            match map.target(get(a, 2).unwrap_or_default()) {
                Some(t) if a[0].1 == "ATTRIB" => attrs.push((t.clone(), clean_text(get(a, 1).unwrap_or_default()))),
                None if a[0].1 == "ATTRIB" => rest.push(a.clone()),
                _ => {}
            }
        }
        // DXF turns counter-clockwise (y up), the symbol quarter turns clockwise on a page.
        let rot = (4 - turns.round() as i32).rem_euclid(4) as u8;
        inserts.push(Insert { ent: e.clone(), name: name.to_string(), at: point(e, 10), rot, attrs });
    }
    (rest, inserts)
}

/// The symbol of a block: its geometry around the base point, `scale` as on the page; the height
/// of a text (that of its capitals) is its size.
fn definition(d: &Drawing, name: &str, scale: f32) -> UserSymbol {
    let (base, ents) = &d.blocks[name];
    let tf = Tf { at: p(-base.x, -base.y), ..Tf::ID }.then(&Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0)));
    let mut geo = Vec::new();
    entities(d, ents, tf, 0, "0", &mut geo, &mut BTreeSet::new());
    let local = |q: P| p(q.x * scale, -q.y * scale);
    let prims = geo.into_iter().map(|(_, g)| symbol_prim(g, local, scale)).collect();
    let key: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    UserSymbol {
        key: format!("dxf_{key}"),
        name: name.to_string(),
        library: "DXF".into(),
        func: Func::Main { mirror: false },
        show_tag: true,
        prims,
        ..Default::default()
    }
}

/// Places the references as symbols with their attributes; returns how many.
pub(super) fn place(prj: &mut Project, at: usize, d: &Drawing, inserts: &[Insert], scale: f32, to_page: impl Fn(P) -> P) -> usize {
    let mut keys: HashMap<&str, String> = HashMap::new();
    for ins in inserts {
        let key = match keys.get(ins.name.as_str()) {
            Some(k) => k.clone(),
            None => {
                let k = crate::ops::merge_symbol_definitions(prj, &[definition(d, &ins.name, scale)]).remove(0);
                keys.insert(&ins.name, k.clone());
                k
            }
        };
        let mut s = SymbolInst { id: prj.new_id(), sym: key, pos: to_page(ins.at * d.unit), rot: ins.rot, ..Default::default() };
        let mut device: Vec<(String, String)> = Vec::new();
        let mut part = None;
        for (target, value) in ins.attrs.iter().filter(|(_, v)| !v.is_empty()) {
            match target {
                AttTarget::Tag => s.set_tag(value.clone()),
                AttTarget::FunctionText => s.function_text = value.clone(),
                AttTarget::Label => s.label = value.clone(),
                AttTarget::Part => part = Some(value.clone()),
                AttTarget::Device(k) => device.push((k.clone(), value.clone())),
            }
        }
        if !s.tag.is_empty() {
            let dev = prj.devices.entry(s.tag.clone()).or_default();
            for (k, v) in device {
                dev.values.entry(k).or_insert(v);
            }
            if let Some(number) = part {
                if !dev.parts.iter().any(|r| r.number == number) {
                    dev.parts.push(PartRef { number, ..Default::default() });
                }
            }
        }
        prj.pages[at].symbols.push(s);
    }
    inserts.len()
}