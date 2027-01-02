//! Macros as component classes (roadmap 2.49, ADR 0017): a macro with parameters
//! ([`Parameter`]) is inserted with values. They choose its drawing, reach the properties of its
//! children through bindings and the inputs of its symbols by name, and have to be one of its
//! combinations when it lists some, which also gives the part. [`MacroClassExt::placed`] makes the plain
//! items of it. A macro without any of these is inserted as it always was. The macros a macro contains
//! are in [`components`], the changes of single values in [`choice`], the configurations made
//! of it in [`instances`].

use crate::geom::P;
use crate::macros::{fill, Macro, MacroExt, MacroVariant};
use crate::model::macro_class::{Binding, Child, ChildKind, Children, Combination, Parameter, ParameterKind, Values};
use crate::model::properties::{ObjectClass, PropDef, ValueMap};
use crate::model::{DeviceData, Project, SymbolInst};
use crate::ops::Clip;
use crate::properties::{self, OverrideLevel};
use crate::symlib::{inputs, library_key, library_symbol, UserSymbol};
use openecraft_base::format_lang::{self, Options, Resolve, ResolveError, Step, Value};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::PartRef;
use std::collections::{BTreeMap, BTreeSet};

pub mod choice;
pub mod components;
pub mod instances;

/// The parameter, or the property of the macro, that chooses the drawing.
pub const VARIANT: &str = "variant";
/// The part of the chosen combination in bindings and placeholders, and the property for the main part of a device.
pub const PART: &str = "part";
/// Before the name of an input in the property of a binding.
const INPUT: &str = "input.";

/// A macro with its values: what is put on the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub clip: Clip,
    /// The description of the page of a macro inserted as one.
    pub page_description: String,
    pub variant: String,
    /// The key of every symbol and text of `clip`: that of the macro, else one made for it ([`all_children`]).
    pub(crate) children: Children,
}

/// The values of an insertion with those that follow from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completed {
    pub values: Values,
    /// The part of the combination; empty: none.
    pub part: String,
}

/// One drawing of a macro: its own or that of a variant.
struct Drawing<'a> {
    name: &'a str,
    clip: &'a Clip,
    page_description: &'a str,
    children: &'a Children,
}

/// What a binding writes.
enum Target {
    Input(String),
    Part,
    Text,
    /// A property of the function or the connection point the symbol is.
    Function(PropDef),
    Device(PropDef),
}

/// `name=value` pairs for a message.
fn listed(values: &Values) -> String {
    values.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join(", ")
}

/// The parameters with their values, asked by the bindings and the rules of components.
struct Scope<'a> {
    parameters: &'a [Parameter],
    values: &'a Completed,
    /// The number of the component the rule is for.
    index: Option<usize>,
}

impl Resolve for Scope<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let [Step { name, index: None, .. }] = steps else { return Err(ResolveError::Unknown) };
        if *name == PART {
            return Ok(if self.values.part.is_empty() { Value::Empty } else { Value::Text(self.values.part.clone()) });
        }
        if let Some(index) = self.index.filter(|_| name == components::INDEX) {
            return Ok(Value::Num(index as f64));
        }
        let parameter = self.parameters.iter().find(|p| p.name == *name).ok_or(ResolveError::Unknown)?;
        let text = self.values.values.get(name).ok_or_else(|| ResolveError::Message(tr_fmt!("The parameter {} has no value", name)))?;
        parameter.input().value(text).map_err(ResolveError::Message)
    }
}

/// The text the expression `value` gives.
fn evaluate(value: &str, parameters: &[Parameter], values: &Completed) -> Result<String, String> {
    result(value, &mut Scope { parameters, values, index: None }).map(|v| v.text())
}

/// What the expression `value` gives.
fn result(value: &str, scope: &mut Scope) -> Result<Value, String> {
    let expr = format_lang::parse(value).map_err(|e| tr_fmt!("Expression {}: {}", value, e))?;
    match format_lang::evaluate(&expr, scope, &Options::default()).value {
        Value::Error(e) => Err(tr_fmt!("Expression {}: {}", value, e)),
        value => Ok(value),
    }
}

/// The library symbol of a symbol of `clip`: its own definition, else that of the project.
fn definition<'a>(prj: &'a Project, clip: &'a Clip, sym: &str) -> Option<&'a UserSymbol> {
    let key = library_key(sym);
    clip.symbol_defs.iter().find(|u| u.key == key).or_else(|| library_symbol(prj, key))
}

/// The definition of the property `key` in the project or among those the macro brings along.
fn property(prj: &Project, m: &Macro, key: &str) -> Option<PropDef> {
    properties::valid_key(prj, key).cloned().or_else(|| m.properties.iter().find(|d| d.key == properties::split_key(key).0).cloned())
}

/// A macro with parameters inserted with values.
pub trait MacroClassExt {
    /// The parameters that can be given: those of the macro and, for one with variants, the choice of
    /// its variant, unless a binding computes it or a placeholder of a macro without parameters has its name.
    fn parameter_list(&self) -> Vec<Parameter>;

    /// The names of the values to ask for when it is inserted, the variant left out: its parameters, then its
    /// placeholders that are none.
    fn value_names(&self) -> Vec<String>;

    /// Whether the macro reads a value `name`: a parameter, or a placeholder of any of its variants.
    fn takes(&self, name: &str) -> bool;

    /// The values `given` with those that follow: from the one combination that has them, else from the
    /// defaults. Blank values and names that are no parameters are passed over. Refused for a value the parameter
    /// does not take, for values no combination has, and when a value is missing.
    fn complete(&self, given: &Values) -> Result<Completed, String>;

    /// The items of the macro with the values `given`: the drawing they choose with its placeholders filled in,
    /// the inputs of its symbols and the properties of its bindings set, and the part of the combination.
    fn placed(&self, prj: &Project, given: &Values) -> Result<Placed, String>;

    /// The values `given` with those that follow from them, the part and the variant: what the placeholders of its
    /// drawings, its panel layout and its planned devices take.
    fn texts(&self, given: &Values) -> Result<Values, String>;

    /// Gives every symbol of the drawings without a key one, made of its tag; those there are stay. A device of the
    /// same tag in two variants gets the same key.
    fn name_children(&mut self);

    /// What is wrong with the parameters, combinations and bindings, whatever the values.
    fn problems(&self, prj: &Project) -> Vec<String>;
}

impl MacroClassExt for Macro {
    fn parameter_list(&self) -> Vec<Parameter> {
        let own = |p: &Parameter| p.name == VARIANT;
        if self.variants.is_empty() || self.variant_binding().is_some() || self.parameters.iter().any(own) || (!self.is_class() && self.placeholders().iter().any(|p| p == VARIANT)) {
            return self.parameters.clone();
        }
        let variant = Parameter { name: VARIANT.into(), kind: ParameterKind::Text, default: Some(self.main_variant().into()), values: self.variant_names() };
        std::iter::once(variant).chain(self.parameters.iter().cloned()).collect()
    }

    fn value_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.parameters.iter().map(|p| p.name.clone()).filter(|n| n != VARIANT).collect();
        let more: Vec<String> = self.placeholders().into_iter().filter(|p| !names.contains(p) && !(self.is_class() && [VARIANT, PART].contains(&p.as_str()))).collect();
        names.extend(more);
        names
    }

    fn takes(&self, name: &str) -> bool {
        self.parameter_list().iter().any(|p| p.name == name) || self.variant_names().iter().any(|v| self.drawn(v).is_some_and(|m| m.placeholders().iter().any(|p| p == name)))
    }

    fn complete(&self, given: &Values) -> Result<Completed, String> {
        let parameters = self.parameter_list();
        let mut values = Values::new();
        for p in &parameters {
            if let Some(text) = given.get(&p.name).filter(|v| !v.trim().is_empty()) {
                values.insert(p.name.clone(), p.check(text)?);
            }
        }
        if !self.wanted.is_empty() && parameters.iter().any(|p| p.name == VARIANT) {
            values.entry(VARIANT.into()).or_insert_with(|| self.wanted.clone());
        }
        let defaults = |values: &Values| {
            let mut all = values.clone();
            for p in &parameters {
                if let Some(default) = p.default.as_ref().filter(|_| !all.contains_key(&p.name)) {
                    all.insert(p.name.clone(), default.clone());
                }
            }
            all
        };
        let fitting = |values: &Values| -> Vec<&Combination> { self.combinations.iter().filter(|c| fits(&parameters, c, values)).collect() };
        let mut part = String::new();
        if !self.combinations.is_empty() {
            let rows = fitting(&values);
            let row = match rows[..] {
                [] => return Err(self.no_combination(&values)),
                [row] => row,
                _ => match fitting(&defaults(&values))[..] {
                    [row] => row,
                    _ => return Err(tr_fmt!("Several combinations fit: give a value for {}", open(&rows, &values).join(", "))),
                },
            };
            for p in &parameters {
                if let Some(value) = row.values.get(&p.name).filter(|_| !values.contains_key(&p.name)) {
                    values.insert(p.name.clone(), p.check(value)?);
                }
            }
            part.clone_from(&row.part);
        }
        let values = defaults(&values);
        match parameters.iter().find(|p| !values.contains_key(&p.name)) {
            Some(p) => Err(tr_fmt!("The parameter {} has no value", p.name)),
            None => Ok(Completed { values, part }),
        }
    }

    fn placed(&self, prj: &Project, given: &Values) -> Result<Placed, String> {
        self.one_drawing()?;
        if !self.is_class() {
            return Ok(Placed { clip: self.resolve(given), page_description: fill(&self.page_description, given), variant: self.main_variant().into(), children: all_children(&self.clip, &self.children) });
        }
        self.placed_class(prj, given).map_err(|e| tr_fmt!("Macro {}: {}", self.name, e))
    }

    fn texts(&self, given: &Values) -> Result<Values, String> {
        if !self.is_class() {
            return Ok(given.clone());
        }
        self.chosen(given).map(|(.., texts)| texts).map_err(|e| tr_fmt!("Macro {}: {}", self.name, e))
    }

    fn name_children(&mut self) {
        let mut all: Vec<(&Clip, &mut Children)> = vec![(&self.clip, &mut self.children)];
        all.extend(self.variants.iter_mut().map(|v| (&v.clip, &mut v.children)));
        for (clip, children) in all {
            name_symbols(clip, children);
        }
    }

    fn problems(&self, prj: &Project) -> Vec<String> {
        if !self.is_class() {
            return Vec::new();
        }
        let parameters = self.parameter_list();
        let mut out = Vec::new();
        if self.kind == crate::macros::MacroKind::Pages {
            out.push(crate::macros::several_with_parameters(self));
        }
        for (i, p) in self.parameters.iter().enumerate() {
            if !inputs::valid_name(&p.name) || p.name == PART {
                out.push(tr_fmt!("{} is no name of a parameter: lowercase letters, digits and _, not part and not a word of the format language", p.name));
            }
            if self.parameters[..i].iter().any(|o| o.name == p.name) {
                out.push(tr_fmt!("The parameter {} is there twice", p.name));
            }
            let free = Parameter { values: Vec::new(), ..p.clone() };
            out.extend(p.values.iter().filter_map(|v| free.check(v).err()));
            out.extend(p.default.as_ref().and_then(|v| p.check(v).err()));
            if p.kind == ParameterKind::Macro && p.values.is_empty() {
                out.push(tr_fmt!("The parameter {} chooses a macro and has to list its values", p.name));
            }
            if p.name == VARIANT {
                let names = self.variant_names();
                out.extend(p.values.iter().filter(|v| !names.contains(v)).map(|v| tr_fmt!("There is no variant {}", v)));
            }
        }
        for (i, c) in self.combinations.iter().enumerate() {
            for (name, value) in &c.values {
                match parameters.iter().find(|p| p.name == *name) {
                    Some(p) => out.extend(p.check(value).err()),
                    None => out.push(tr_fmt!("{} is no parameter of the macro", name)),
                }
            }
            if self.combinations[..i].iter().any(|o| fits(&parameters, o, &c.values)) {
                out.push(tr_fmt!("Two combinations allow the same values: {}", listed(&c.values)));
            }
        }
        for (i, b) in self.bindings.iter().enumerate() {
            if self.bindings[..i].iter().any(|o| o.child == b.child && o.property == b.property) {
                out.push(tr_fmt!("{} of {} is bound twice", b.property, b.child));
            }
            match format_lang::parse(&b.value) {
                Err(e) => out.push(tr_fmt!("Expression {}: {}", b.value, e)),
                Ok(expr) => out.extend(format_lang::names(&expr).into_iter().filter(|n| n != PART && !parameters.iter().any(|p| p.name == *n)).map(|n| tr_fmt!("{} is no parameter of the macro", n))),
            }
            if b.child.is_empty() {
                if b.property != VARIANT {
                    out.push(tr_fmt!("{} is no property a binding can write here", b.property));
                }
                continue;
            }
            let mut there = false;
            for d in self.drawings() {
                if let Some(child) = d.children.get(&b.child).filter(|c| exists(d.clip, **c)) {
                    there = true;
                    out.extend(self.target(prj, d.clip, *child, &b.property).err());
                }
            }
            if !there {
                out.push(tr_fmt!("The child {} of a binding is not there", b.child));
            }
        }
        if self.combinations.iter().any(|c| !c.part.is_empty()) && !self.binds_part() && self.drawings().any(|d| sole_device(d.clip).is_none()) {
            out.push(tr("The combinations have parts, but the macro has not exactly one device: bind part to the device that takes it").into());
        }
        self.missing_inputs(prj, &parameters, &mut out);
        let mut seen = BTreeSet::new();
        out.retain(|p| seen.insert(p.clone()));
        out
    }
}

/// The steps of [`MacroClassExt`].
trait Steps {
    fn drawings(&self) -> impl Iterator<Item = Drawing<'_>>;

    fn drawing(&self, name: &str) -> Option<Drawing<'_>>;

    /// The binding that computes the variant.
    fn variant_binding(&self) -> Option<&Binding>;

    /// Why values no combination has are refused, with those there are.
    fn no_combination(&self, values: &Values) -> String;

    fn placed_class(&self, prj: &Project, given: &Values) -> Result<Placed, String>;

    /// The completed values, the variant they choose and the texts of its placeholders.
    fn chosen(&self, given: &Values) -> Result<(Completed, String, Values), String>;

    /// Whether a binding gives a device its part.
    fn binds_part(&self) -> bool;

    /// What the binding of `property` of the child writes.
    fn target(&self, prj: &Project, clip: &Clip, child: Child, key: &str) -> Result<Target, String>;

    /// Leaves the data of the parts of the other combinations out of the clip, and brings that of the chosen one,
    /// which may be kept with another drawing.
    fn keep_parts(&self, prj: &Project, clip: &mut Clip);

    /// The inputs of its symbols that no parameter, binding, saved value or default supplies.
    fn missing_inputs(&self, prj: &Project, parameters: &[Parameter], out: &mut Vec<String>);
}

impl Steps for Macro {
    fn drawings(&self) -> impl Iterator<Item = Drawing<'_>> {
        let own = Drawing { name: self.main_variant(), clip: &self.clip, page_description: &self.page_description, children: &self.children };
        std::iter::once(own).chain(self.variants.iter().map(|v| Drawing { name: &v.name, clip: &v.clip, page_description: &v.page_description, children: &v.children }))
    }

    fn drawing(&self, name: &str) -> Option<Drawing<'_>> {
        self.drawings().find(|d| d.name == name)
    }

    fn variant_binding(&self) -> Option<&Binding> {
        self.bindings.iter().find(|b| b.child.is_empty() && b.property == VARIANT)
    }

    fn no_combination(&self, values: &Values) -> String {
        const SHOWN: usize = 6;
        let mut rows: Vec<String> = self.combinations.iter().take(SHOWN).map(|c| listed(&c.values)).collect();
        if self.combinations.len() > SHOWN {
            rows.push("…".into());
        }
        tr_fmt!("No combination has {}. Possible: {}", listed(values), rows.join("; "))
    }

    fn chosen(&self, given: &Values) -> Result<(Completed, String, Values), String> {
        let completed = self.complete(given)?;
        let variant = match self.variant_binding() {
            Some(b) => evaluate(&b.value, &self.parameter_list(), &completed)?,
            None => completed.values.get(VARIANT).cloned().unwrap_or_else(|| self.main_variant().into()),
        };
        let mut texts: Values = given.clone();
        texts.extend(completed.values.clone());
        if !completed.part.is_empty() {
            texts.insert(PART.into(), completed.part.clone());
        }
        texts.entry(VARIANT.into()).or_insert_with(|| variant.clone());
        Ok((completed, variant, texts))
    }

    fn placed_class(&self, prj: &Project, given: &Values) -> Result<Placed, String> {
        let parameters = self.parameter_list();
        let (completed, variant, texts) = self.chosen(given)?;
        let drawing = self.drawing(&variant).ok_or_else(|| tr_fmt!("There is no variant {}", variant))?;
        // The drawing of a further representation type is one for all variants, and has no children to bind.
        let further = self.further();
        let mut clip = Macro { clip: further.unwrap_or(drawing.clip).clone(), ..Default::default() }.resolve(&texts);
        let mut set_inputs: BTreeMap<u64, Values> = BTreeMap::new();
        let mut writes = Vec::new();
        for b in self.bindings.iter().filter(|b| !b.child.is_empty() && further.is_none()) {
            let Some(child) = drawing.children.get(&b.child).filter(|c| exists(&clip, **c)) else {
                if self.drawings().any(|d| d.name != drawing.name && d.children.contains_key(&b.child)) {
                    continue; // A child of another variant.
                }
                return Err(tr_fmt!("The child {} of a binding is not there", b.child));
            };
            let text = evaluate(&b.value, &parameters, &completed)?;
            match self.target(prj, &clip, *child, &b.property)? {
                Target::Input(name) => {
                    set_inputs.entry(child.item).or_default().insert(name, text);
                }
                target => writes.push((*child, target, b.property.as_str(), text)),
            }
        }
        draw_inputs(prj, &mut clip, &completed.values, &set_inputs)?;
        for (child, target, key, text) in writes {
            write(&mut clip, child, &target, key, &text)?;
        }
        // A binding to a child of another variant gives this one no part.
        let binds_part = self.bindings.iter().any(|b| b.property == PART && (further.is_some() || drawing.children.contains_key(&b.child)));
        if !completed.part.is_empty() && !binds_part {
            match sole_device(&clip) {
                Some(tag) => set_part(&mut clip, &tag, &completed.part),
                None if further.is_some() => {}
                None => return Err(tr("The combinations have parts, but the macro has not exactly one device: bind part to the device that takes it").into()),
            }
        } else if let Some(tag) = sole_device(&clip).filter(|_| completed.part.is_empty() && !binds_part) {
            // Without a part of its own the combination does not get the one of another, drawn with the device.
            let drawn = clip.devices.get(&tag).and_then(|d| d.parts.iter().find(|p| p.role.is_main())).map(|p| p.number.clone());
            if drawn.is_some_and(|n| !n.is_empty() && self.combinations.iter().any(|c| c.part == n)) {
                set_part(&mut clip, &tag, "");
            }
        }
        self.keep_parts(prj, &mut clip);
        let children = further.map_or_else(|| all_children(drawing.clip, drawing.children), |clip| all_children(clip, &Children::new()));
        Ok(Placed { clip, page_description: fill(drawing.page_description, &texts), variant, children })
    }

    fn binds_part(&self) -> bool {
        self.bindings.iter().any(|b| b.property == PART)
    }

    fn target(&self, prj: &Project, clip: &Clip, child: Child, key: &str) -> Result<Target, String> {
        let not_one = || tr_fmt!("{} is no property a binding can write here", key);
        if child.kind == ChildKind::Text {
            return if key == "text" { Ok(Target::Text) } else { Err(not_one()) };
        }
        let s = clip.symbols.iter().find(|s| s.id == child.item).ok_or_else(not_one)?;
        if let Some(name) = key.strip_prefix(INPUT) {
            let known = definition(prj, clip, &s.sym).is_some_and(|u| u.inputs.iter().any(|i| i.name == name));
            return if known { Ok(Target::Input(name.into())) } else { Err(tr_fmt!("{} is no input of the symbol", name)) };
        }
        if key == PART {
            return if s.tag.is_empty() { Err(not_one()) } else { Ok(Target::Part) };
        }
        let d = property(prj, self, key).ok_or_else(|| tr_fmt!("Unknown property: {}", key))?;
        if d.read_only || d.locked() || d.setting || !d.allows(OverrideLevel::Object) {
            return Err(tr_fmt!("{} cannot be changed", d.title()));
        }
        let is = |class| crate::schema::applies(&d, class);
        // A further placement has no function data of its own: it is written at the function.
        if is(ObjectClass::Device) && !s.tag.is_empty() && !(s.is_placement() && key == "device.function_text") {
            Ok(Target::Device(d))
        } else if !s.is_placement() && (is(ObjectClass::Function) || is(ObjectClass::Terminal) || is(ObjectClass::PlcPoint)) && (!d.field || FUNCTION_FIELDS.contains(&key)) {
            Ok(Target::Function(d))
        } else {
            Err(not_one())
        }
    }

    fn keep_parts(&self, prj: &Project, clip: &mut Clip) {
        let mut used: BTreeSet<&str> = clip.devices.values().flat_map(|d| d.parts.iter().map(|p| p.number.as_str())).collect();
        used.extend(clip.device_part_additions.values().flatten().map(String::as_str));
        used.extend(clip.cables.iter().map(|c| c.part.as_str()));
        used.extend(clip.symbols.iter().map(|s| s.area_part.as_str()).filter(|n| !n.is_empty()));
        let offered: BTreeSet<&str> = self.combinations.iter().map(|c| c.part.as_str()).collect();
        clip.parts.retain(|p| used.contains(p.number.as_str()) || !offered.contains(p.number.as_str()));
        for number in used.into_iter().filter(|n| offered.contains(n)) {
            if !clip.parts.iter().any(|p| p.number == number) && !prj.parts.iter().any(|p| p.number == number) {
                let part = self.drawings().find_map(|d| d.clip.parts.iter().find(|p| p.number == number));
                clip.parts.extend(part.cloned());
            }
        }
    }

    fn missing_inputs(&self, prj: &Project, parameters: &[Parameter], out: &mut Vec<String>) {
        for d in self.drawings() {
            for s in &d.clip.symbols {
                let Some(u) = definition(prj, d.clip, &s.sym) else { continue };
                let saved = inputs::values_of(&s.sym);
                let bound = |name: &str| self.bindings.iter().any(|b| b.property.strip_prefix(INPUT) == Some(name) && d.children.get(&b.child).is_some_and(|c| c.kind == ChildKind::Symbol && c.item == s.id));
                for i in u.inputs.iter().filter(|i| i.default.is_none() && !saved.contains_key(&i.name)) {
                    if !parameters.iter().any(|p| p.name == i.name) && !bound(&i.name) {
                        out.push(tr_fmt!("{}: the input {} of its symbol has no value", if s.tag.is_empty() { &u.name } else { &s.tag }, i.name));
                    }
                }
            }
        }
    }
}

/// Brings the parts of `old`, a drawing of the macro, into the one that replaces it: the combinations it does not
/// show have theirs there.
pub(crate) fn bring_parts(m: &Macro, old: &Clip, clip: &mut Clip) {
    if m.is_class() {
        let more: Vec<_> = old.parts.iter().filter(|p| !clip.parts.iter().any(|q| q.number == p.number)).cloned().collect();
        clip.parts.extend(more);
    }
}

/// Whether the combination has the values there are.
fn fits(parameters: &[Parameter], c: &Combination, values: &Values) -> bool {
    c.values.iter().all(|(name, value)| match (values.get(name), parameters.iter().find(|p| p.name == *name)) {
        (Some(given), Some(p)) => p.same(given, value),
        (Some(given), None) => given == value,
        (None, _) => true,
    })
}

/// The parameters without a value in which the combinations `rows` differ.
fn open(rows: &[&Combination], values: &Values) -> Vec<String> {
    let names: BTreeSet<&String> = rows.iter().flat_map(|c| c.values.keys()).filter(|n| !values.contains_key(*n)).collect();
    names.into_iter().filter(|n| rows.iter().any(|c| c.values.get(*n) != rows[0].values.get(*n))).cloned().collect()
}

fn exists(clip: &Clip, child: Child) -> bool {
    match child.kind {
        ChildKind::Symbol => clip.symbols.iter().any(|s| s.id == child.item),
        ChildKind::Text => clip.texts.iter().any(|t| t.id == child.item),
    }
}

/// The key of a child for the symbol `s`: its tag without its signs, else `x`.
fn key_of(s: &SymbolInst) -> String {
    let tag: String = s.tag.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    if tag.starts_with(|c: char| c.is_ascii_lowercase()) {
        tag
    } else {
        format!("x{tag}")
    }
}

/// The tag of the device of a clip with only one.
fn sole_device(clip: &Clip) -> Option<String> {
    let tags: BTreeSet<&str> = clip.symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect();
    match tags.len() {
        1 => tags.first().map(|t| t.to_string()),
        _ => None,
    }
}

/// Makes `number` the main part of the device `tag` ("" takes it away); its other parts stay.
fn set_part(clip: &mut Clip, tag: &str, number: &str) {
    if set_main_part(clip.devices.entry(tag.to_string()).or_default(), number, 0) {
        // The functions were paired with the templates of the part there was.
        clip.symbols.iter_mut().filter(|s| s.tag == tag).for_each(|s| s.template = 0);
    }
}

/// [`set_part`] for a device; a part it had none of gets the row `id`. Returns whether it changed.
pub(crate) fn set_main_part(device: &mut DeviceData, number: &str, id: u64) -> bool {
    let number = number.trim();
    device.part.clear();
    let at = device.parts.iter().position(|p| p.role.is_main());
    match at {
        Some(i) if device.parts[i].number == number => return false,
        Some(i) if number.is_empty() => {
            device.parts.remove(i);
        }
        Some(i) => device.parts[i].number = number.to_string(),
        None if number.is_empty() => return false,
        None => device.parts.insert(0, PartRef { id, number: number.to_string(), count: 1, ..Default::default() }),
    }
    true
}

/// The fields of a function a binding can write.
const FUNCTION_FIELDS: [&str; 4] = ["function.label", "function.function_text", "terminal.number", "plc.address"];

/// Writes `text` into a property of the child, checked as when it is typed.
fn write(clip: &mut Clip, child: Child, target: &Target, key: &str, text: &str) -> Result<(), String> {
    let value = match target {
        Target::Function(d) | Target::Device(d) => d.check(text)?,
        _ => text.to_string(),
    };
    store(clip, child, target, key, &value);
    Ok(())
}

/// [`write`] without the check.
fn store(clip: &mut Clip, child: Child, target: &Target, key: &str, text: &str) {
    if child.kind == ChildKind::Text {
        clip.texts.iter_mut().filter(|t| t.id == child.item).for_each(|t| t.text = text.to_string());
        return;
    }
    let Some(i) = clip.symbols.iter().position(|s| s.id == child.item) else { return };
    let tag = clip.symbols[i].tag.clone();
    match target {
        Target::Part => set_part(clip, &tag, text),
        Target::Function(d) => {
            let value = text.to_string();
            let s = &mut clip.symbols[i];
            match key {
                "function.function_text" => s.function_text = value,
                "function.label" | "terminal.number" | "plc.address" => s.label = value,
                _ if value.is_empty() => {
                    s.values.take(key);
                }
                _ => s.values.put_text(key.to_string(), properties::to_map(d, &value)),
            }
        }
        Target::Device(d) => {
            let value = text.to_string();
            if key == "device.function_text" {
                clip.symbols[i].function_text = value;
                return;
            }
            let device = clip.devices.entry(tag).or_default();
            match key {
                "device.description" => device.description = value,
                _ if value.is_empty() => {
                    device.values.remove(key);
                }
                _ => {
                    device.values.insert(key.to_string(), properties::to_map(d, &value));
                }
            }
        }
        Target::Input(_) | Target::Text => {}
    }
}

/// Gives every symbol of `clip` without a key one, made of its tag.
fn name_symbols(clip: &Clip, children: &mut Children) {
    let named: BTreeSet<u64> = children.values().filter(|c| c.kind == ChildKind::Symbol).map(|c| c.item).collect();
    for s in clip.symbols.iter().filter(|s| !named.contains(&s.id)) {
        insert_named(children, key_of(s), Child { kind: ChildKind::Symbol, item: s.id });
    }
}

fn insert_named(children: &mut Children, base: String, child: Child) {
    let free = |key: &String| !children.contains_key(key);
    let key = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(free).unwrap_or(base);
    children.insert(key, child);
}

/// `children` with a key for every other symbol and text of `clip` too: how a placed macro knows its items. The same
/// drawing always gives the same ones.
pub(crate) fn all_children(clip: &Clip, children: &Children) -> Children {
    let mut all = children.clone();
    all.retain(|_, c| exists(clip, *c));
    name_symbols(clip, &mut all);
    let named: BTreeSet<u64> = all.values().filter(|c| c.kind == ChildKind::Text).map(|c| c.item).collect();
    for t in clip.texts.iter().filter(|t| !named.contains(&t.id)) {
        insert_named(&mut all, format!("text_{}", t.id), Child { kind: ChildKind::Text, item: t.id });
    }
    all
}

/// The inputs of the symbol `item` of the variant `variant` that a parameter of the same name or a binding gives.
pub(crate) fn fed_inputs(m: &Macro, variant: &str, item: u64) -> BTreeSet<String> {
    let mut fed: BTreeSet<String> = m.parameter_list().into_iter().filter(|_| m.is_class()).map(|p| p.name).collect();
    if let Some(d) = m.drawing(variant).filter(|_| m.further().is_none()) {
        let here = |b: &&Binding| d.children.get(&b.child).is_some_and(|c| c.kind == ChildKind::Symbol && c.item == item);
        fed.extend(m.bindings.iter().filter(here).filter_map(|b| b.property.strip_prefix(INPUT)).map(String::from));
    }
    fed
}

/// The drawing of `placed` before its values were put in, with a text no value gives in every property they write:
/// stands for the former drawing of a box whose values or macro of that time are not known any more.
pub(crate) fn unset(prj: &Project, m: &Macro, placed: &Placed) -> Clip {
    const OPEN: &str = "{}";
    let Some(drawing) = m.drawing(&placed.variant) else { return Clip::default() };
    let mut clip = m.further().unwrap_or(drawing.clip).clone();
    for s in &mut clip.symbols {
        let fed = fed_inputs(m, &placed.variant, s.id);
        let mut values = inputs::values_of(&s.sym);
        values.retain(|name, _| !fed.contains(name));
        s.sym = inputs::with_values(&s.sym, &values);
    }
    for b in m.bindings.iter().filter(|_| m.further().is_none()) {
        let Some(child) = drawing.children.get(&b.child).filter(|c| exists(drawing.clip, **c)) else { continue };
        match m.target(prj, drawing.clip, *child, &b.property) {
            Ok(target) => store(&mut clip, *child, &target, &b.property, OPEN),
            Err(_) => continue,
        }
    }
    if let Some(tag) = sole_device(&clip).filter(|_| m.combinations.iter().any(|c| !c.part.is_empty()) && !m.binds_part()) {
        set_part(&mut clip, &tag, OPEN);
    }
    clip
}

/// Draws the symbols of `clip` with their inputs: a bound one (`bound`, by symbol) as its binding gives it, else
/// that of the parameter of the same name, else as it was saved. The wires of the clip follow the connection points
/// that move; one with a wire is not taken away.
fn draw_inputs(prj: &Project, clip: &mut Clip, values: &Values, bound: &BTreeMap<u64, Values>) -> Result<(), String> {
    let mut changes = Vec::new();
    for s in &clip.symbols {
        let Some(u) = definition(prj, clip, &s.sym).filter(|u| !u.inputs.is_empty()) else { continue };
        let mut all = inputs::values_of(&s.sym);
        all.retain(|name, _| u.inputs.iter().any(|i| i.name == *name));
        for i in &u.inputs {
            if let Some(value) = bound.get(&s.id).and_then(|b| b.get(&i.name)).or_else(|| values.get(&i.name)) {
                all.insert(i.name.clone(), value.clone());
            }
        }
        let key = inputs::with_values(&s.sym, &inputs::checked(&u.inputs, &all)?);
        if key != s.sym {
            changes.push((s.id, key));
        }
    }
    if changes.is_empty() {
        return Ok(());
    }
    // The change of a placed symbol, on a page with the symbols and the wires of the clip.
    let mut sheet = Project { standards: prj.standards.clone(), symbols: clip.symbol_defs.clone(), ..Default::default() };
    for s in &clip.symbols {
        if let Some(u) = prj.symbols.iter().find(|u| u.key == library_key(&s.sym)) {
            if !sheet.symbols.iter().any(|x| x.key == u.key) {
                sheet.symbols.push(u.clone());
            }
        }
    }
    let page = &mut sheet.pages[0];
    page.symbols = std::mem::take(&mut clip.symbols);
    page.wires = std::mem::take(&mut clip.wires);
    page.junctions = std::mem::take(&mut clip.junctions);
    page.conn_defs = std::mem::take(&mut clip.conn_defs);
    for (id, key) in changes {
        crate::symbol_inputs::redraw_as(&mut sheet, 0, id, &key)?;
    }
    let page = &mut sheet.pages[0];
    clip.symbols = std::mem::take(&mut page.symbols);
    clip.wires = std::mem::take(&mut page.wires);
    clip.junctions = std::mem::take(&mut page.junctions);
    clip.conn_defs = std::mem::take(&mut page.conn_defs);
    Ok(())
}

/// The keys `children` of the items of `old` for those of `new`, a drawing made anew: an item of the same symbol at
/// the same place, else any at that place, else the only one of the symbol that is left. A child that is not found has
/// no key.
pub fn rematch(old: &Clip, children: &Children, new: &Clip) -> Children {
    let origin = |clip: &Clip| Some(clip.bounds()).filter(|b| b.is_valid()).map_or(P::default(), |b| b.min);
    rematch_at((old, origin(old)), children, (new, origin(new)))
}

/// [`rematch`] with the point of each drawing that lies on that of the other.
pub(crate) fn rematch_at(old: (&Clip, P), children: &Children, new: (&Clip, P)) -> Children {
    type Item = (ChildKind, u64, String, P);
    let items = |(clip, at): (&Clip, P)| -> Vec<Item> {
        let symbols = clip.symbols.iter().map(|s| (ChildKind::Symbol, s.id, library_key(&s.sym).to_string(), s.pos - at));
        symbols.chain(clip.texts.iter().map(|t| (ChildKind::Text, t.id, String::new(), t.pos - at))).collect()
    };
    let near = |a: &Item, b: &Item| (a.3.x - b.3.x).abs() < 1.0 && (a.3.y - b.3.y).abs() < 1.0;
    let (had, mut left) = (items(old), items(new));
    let mut open: Vec<(&String, &Item)> = children.iter().filter_map(|(key, c)| Some((key, had.iter().find(|i| i.0 == c.kind && i.1 == c.item)?))).collect();
    let mut out = Children::new();
    let mut take = |same: &dyn Fn(&Item, &Item) -> bool, sole: bool| {
        open.retain(|(key, was)| {
            let mut found = (0..left.len()).filter(|&i| left[i].0 == was.0 && same(was, &left[i]));
            let Some(i) = found.next() else { return true };
            if sole && found.next().is_some() {
                return true;
            }
            let item = left.remove(i);
            out.insert(key.to_string(), Child { kind: item.0, item: item.1 });
            false
        });
    };
    take(&|a, b| a.2 == b.2 && near(a, b), false);
    take(&near, false);
    take(&|a, b| a.2 == b.2, true);
    out
}

/// The variant as a new drawing of the macro whose own is `clip` with `children`: what is drawn alike has its keys.
pub(crate) fn keyed(v: MacroVariant, clip: &Clip, children: &Children) -> MacroVariant {
    MacroVariant { children: rematch(clip, children, &v.clip), ..v }
}

#[cfg(test)]
mod tests;
