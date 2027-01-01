//! The scheme kinds of the generic scheme editor (#1126): which fields the items of a kind have and the command
//! that puts one into the project. The editor draws its form from the fields and runs the command, so a kind
//! has no dialog of its own; the command checks what it is given. A new kind is a row of [`KINDS`].

use openecraft_core::item_numbers;
use openecraft_core::model::comparison::ComparisonScheme;
use openecraft_core::model::{workflow_bundle, Project};
use openecraft_i18n::tr_const;
use serde_json::{json, Map, Value};

/// A value of a scheme and what it is called.
pub type Choice = (&'static str, &'static str);

/// How a field is edited, which is also the JSON it holds.
#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Text,
    Flag,
    /// A whole number of 0 or more, with the one a file that leaves it out means.
    Count(u64),
    /// One of these texts.
    Choice(&'static [Choice]),
    /// A list of texts.
    Texts,
    /// Texts by their names.
    Map,
    /// An object with fields of its own.
    Group(&'static [Field]),
    /// As [`Edit::Group`], or nothing.
    Optional(&'static [Field]),
    /// A list of objects.
    List(&'static [Field]),
    /// A scheme of this library kind by its `id` and `name`, or nothing.
    Scheme(&'static str),
}

/// A field of a scheme.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// Its JSON key.
    pub key: &'static str,
    /// Translated where it is shown, as `help`.
    pub title: &'static str,
    pub help: &'static str,
    pub edit: Edit,
}

/// How the command of a kind takes a scheme.
#[derive(Clone, Copy, Debug)]
pub enum Command {
    /// The fields are its parameters; `remove` takes the scheme out.
    Fields(&'static str),
    /// The scheme is the parameter `param` of `set`; `remove` is a command that takes the name.
    Object { set: &'static str, param: &'static str, remove: &'static str },
}

/// A kind of scheme.
#[derive(Clone, Copy, Debug)]
pub struct SchemeKind {
    /// The library kind (`openecraft_core::model::standards::HELD`).
    pub kind: &'static str,
    pub title: &'static str,
    /// The field a scheme is found by.
    pub name: Field,
    pub fields: &'static [Field],
    pub command: Command,
    /// The schemes the program ships, which one of the project takes the place of.
    pub shipped: fn() -> Vec<Value>,
    /// The command that lets the project use the scheme of a name.
    pub uses: Option<&'static str>,
}

const fn field(key: &'static str, title: &'static str, help: &'static str, edit: Edit) -> Field {
    Field { key, title, help, edit }
}

const NAME: Field = field("name", tr_const!("Name"), "", Edit::Text);
const EXPRESSION: &str = tr_const!("An expression of the format language over value, the text of the column, e.g. upper(trim(value))");
const COLUMN: Field = field("column", tr_const!("Column"), tr_const!("Heading of the column in the file"), Edit::Text);
const CONVERT: Field = field("convert", tr_const!("Conversion"), EXPRESSION, Edit::Text);

const COMPARED: &[Choice] = &[("page", tr_const!("Page")), ("device", tr_const!("Device")), ("function", tr_const!("Function")), ("cable", tr_const!("Cable")), ("part", tr_const!("Part"))];
const MATCH_KEYS: &[Field] = &[
    field("format", tr_const!("Format"), tr_const!("A format of the format language, evaluated for each object; objects of the same value pair"), Edit::Text),
    field("within", tr_const!("Within"), tr_const!("Pairs only objects in the same paired page or device"), Edit::Flag),
];
const COMPARED_KINDS: &[Field] = &[
    field("kind", tr_const!("Kind"), "", Edit::Choice(COMPARED)),
    field("keys", tr_const!("Matching keys"), tr_const!("Tried in order; each pairs what the ones before left"), Edit::List(MATCH_KEYS)),
    field("properties", tr_const!("Properties"), tr_const!("The keys of the properties compared, one per line"), Edit::Texts),
    field("added_removed", tr_const!("Added and removed"), tr_const!("Whether an object only one project has counts as a change"), Edit::Flag),
];
const SEGMENTS: &[Field] = &[
    field("key", tr_const!("Key"), tr_const!("The segment points is compared with the connection points of the item"), Edit::Text),
    field("name", tr_const!("Name"), tr_const!("Empty: that of the shipped segment of the key"), Edit::Text),
    field("step", tr_const!("Step"), tr_const!("The step of new numbers"), Edit::Count(1)),
];
const NUMBERED: &[Choice] = &[("symbol", tr_const!("Symbols")), ("function_definition", tr_const!("Function definitions"))];
const ELEMENTS: &[Field] = &[
    field("kind", tr_const!("Kind"), "", Edit::Choice(&[("separator", tr_const!("Separator text")), ("counter", tr_const!("Counter"))])),
    field("text", tr_const!("Text"), tr_const!("Of a separator"), Edit::Text),
    field("characters", tr_const!("Characters"), tr_const!("Of a counter, in their order; empty: numeric"), Edit::Text),
    field("width", tr_const!("Width"), tr_const!("The fewest characters of the counter"), Edit::Count(0)),
    field("filler", tr_const!("Filler"), tr_const!("Fills a shorter value up to the width"), Edit::Text),
];
const DEVICE_FIELDS: &[Field] = &[field("field", tr_const!("Field"), "", Edit::Choice(&[("description", tr_const!("Description")), ("part", tr_const!("Part"))])), COLUMN, CONVERT];
const MISSING: &[Choice] = &[("leave", tr_const!("Leave as it is")), ("mark", tr_const!("List it")), ("delete", tr_const!("Propose to delete it"))];
const CHARSET: &[Field] = &[
    field("extra", tr_const!("Characters"), tr_const!("Characters accepted besides letters and digits"), Edit::Text),
    field("replacement", tr_const!("Replacement"), tr_const!("What a character that is not accepted becomes"), Edit::Text),
    field("unicode", tr_const!("Letters of any script"), "", Edit::Flag),
    field("max_len", tr_const!("Longest name"), tr_const!("0: any length"), Edit::Count(0)),
    field("no_leading_digit", tr_const!("No digit at the start"), "", Edit::Flag),
    field("collapse", tr_const!("No two replacements in a row"), "", Edit::Flag),
];

/// The schemes a workflow bundle can name (`workflow_bundle::SCHEMES`).
const BUNDLED: &[Field] = &[
    field("check_scheme", tr_const!("Check scheme"), "", Edit::Scheme("check_scheme")),
    field("comparison_scheme", tr_const!("Comparison scheme"), tr_const!("Compares another project with this one"), Edit::Scheme("comparison_scheme")),
    field("import_scheme", tr_const!("Import scheme"), tr_const!("Reads the lists of other systems"), Edit::Scheme("import_scheme")),
    field("labeling_scheme", tr_const!("Labeling scheme"), "", Edit::Scheme("labeling_scheme")),
    field("revision_style", tr_const!("Revision style"), "", Edit::Scheme("revision_style")),
    field("revision_index_scheme", tr_const!("Numbering scheme of the revision index"), "", Edit::Scheme("revision_index_scheme")),
];

/// The kinds the editor offers. Marking, check, property and report schemes and revision styles are edited where
/// they are used, with previews a form cannot give.
pub const KINDS: &[SchemeKind] = &[
    SchemeKind {
        kind: "comparison_scheme",
        title: tr_const!("Comparison schemes"),
        name: NAME,
        fields: &[
            field("kinds", tr_const!("Objects compared"), "", Edit::List(COMPARED_KINDS)),
            field("settings", tr_const!("Compare the project settings too"), "", Edit::Flag),
        ],
        command: Command::Fields("set_comparison_scheme"),
        shipped: || vec![json!(ComparisonScheme::standard())],
        uses: None,
    },
    SchemeKind {
        kind: "numbering_scheme",
        title: tr_const!("Numbering schemes of the library"),
        name: field("kind", tr_const!("Items numbered"), "", Edit::Choice(NUMBERED)),
        fields: &[field("segments", tr_const!("Segments of the number"), "", Edit::List(SEGMENTS))],
        command: Command::Fields("set_numbering_scheme"),
        shipped: || {
            let shipped = Project::default();
            item_numbers::schemes(&shipped)
                .iter()
                .map(|s| json!({ "kind": s.kind, "segments": s.segments.iter().map(|g| json!({ "key": g.key, "name": g.name, "step": g.step })).collect::<Vec<_>>() }))
                .collect()
        },
        uses: None,
    },
    SchemeKind {
        kind: "revision_index_scheme",
        title: tr_const!("Numbering schemes of the revision index"),
        name: NAME,
        fields: &[field("elements", tr_const!("Elements"), tr_const!("Separators and one counter"), Edit::List(ELEMENTS))],
        command: Command::Fields("set_revision_index_scheme"),
        shipped: Vec::new,
        uses: None,
    },
    SchemeKind {
        kind: "import_scheme",
        title: tr_const!("Import schemes"),
        name: NAME,
        fields: &[
            field("system", tr_const!("System"), tr_const!("The system the IDs of the file belong to; empty: the one the import is given"), Edit::Text),
            field("key", tr_const!("Device tag"), "", Edit::Group(&[COLUMN, CONVERT])),
            field("id", tr_const!("ID of the other system"), "", Edit::Group(&[COLUMN, CONVERT])),
            field("fields", tr_const!("Fields"), "", Edit::List(DEVICE_FIELDS)),
            field("missing", tr_const!("A device the file no longer names"), "", Edit::Choice(MISSING)),
        ],
        command: Command::Object { set: "set_import_scheme", param: "scheme", remove: "remove_import_scheme" },
        shipped: Vec::new,
        uses: None,
    },
    SchemeKind {
        kind: "export_profile",
        title: tr_const!("Export profiles"),
        name: NAME,
        fields: &[
            field("exporter", tr_const!("Export"), tr_const!("The name of the export, as list_exports gives it"), Edit::Text),
            field("language", tr_const!("Language"), tr_const!("A language of the project; empty: the source language"), Edit::Text),
            field("options", tr_const!("Parameters"), tr_const!("name = value, one per line"), Edit::Map),
            field("charset", tr_const!("Characters the target accepts"), "", Edit::Optional(CHARSET)),
        ],
        command: Command::Object { set: "set_export_profile", param: "profile", remove: "remove_export_profile" },
        shipped: Vec::new,
        uses: None,
    },
    SchemeKind {
        kind: workflow_bundle::KIND,
        title: tr_const!("Workflow bundles"),
        name: NAME,
        fields: &[
            field("description", tr_const!("Description"), "", Edit::Text),
            field("schemes", tr_const!("Schemes"), tr_const!("A kind without a scheme keeps the one the project uses"), Edit::Group(BUNDLED)),
        ],
        command: Command::Fields("set_workflow_bundle"),
        shipped: Vec::new,
        uses: Some("use_workflow_bundle"),
    },
];

/// The value a new field starts with.
pub fn initial(edit: Edit) -> Value {
    match edit {
        Edit::Text => json!(""),
        Edit::Flag => json!(false),
        Edit::Count(n) => json!(n),
        Edit::Choice(all) => json!(all[0].0),
        Edit::Texts | Edit::List(_) => json!([]),
        Edit::Map => json!({}),
        Edit::Group(fields) => object(fields),
        Edit::Optional(_) | Edit::Scheme(_) => Value::Null,
    }
}

/// An object with these fields as they start.
pub fn object(fields: &[Field]) -> Value {
    Value::Object(fields.iter().map(|f| (f.key.to_string(), initial(f.edit))).collect())
}

/// `given` with the fields a file leaves out as they start.
fn filled(fields: &[Field], given: &mut Map<String, Value>) {
    for f in fields {
        let v = given.entry(f.key).or_insert_with(|| initial(f.edit));
        match (f.edit, v) {
            (Edit::Group(inner) | Edit::Optional(inner), Value::Object(o)) => filled(inner, o),
            (Edit::List(inner), Value::Array(rows)) => rows.iter_mut().filter_map(Value::as_object_mut).for_each(|o| filled(inner, o)),
            _ => {}
        }
    }
}

/// Every field of `v` holds what its form edits: a file may hold anything.
fn fits(fields: &[Field], v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    fields.iter().all(|f| {
        let Some(v) = o.get(f.key) else { return true };
        match f.edit {
            Edit::Text | Edit::Choice(_) => v.is_string(),
            Edit::Flag => v.is_boolean(),
            Edit::Count(_) => v.is_u64(),
            Edit::Texts => v.as_array().is_some_and(|all| all.iter().all(Value::is_string)),
            Edit::Map => v.as_object().is_some_and(|all| all.values().all(Value::is_string)),
            Edit::Group(inner) => fits(inner, v),
            Edit::Optional(inner) => v.is_null() || fits(inner, v),
            Edit::Scheme(_) => v.is_null() || (v["id"].is_string() && v["name"].is_string()),
            Edit::List(inner) => v.as_array().is_some_and(|rows| rows.iter().all(|row| fits(inner, row))),
        }
    })
}

/// The kind of [`KINDS`] named as the library kind.
pub fn kind(kind: &str) -> Option<&'static SchemeKind> {
    KINDS.iter().find(|k| k.kind == kind)
}

impl SchemeKind {
    /// A new scheme.
    pub fn new_scheme(&self) -> Value {
        let mut v = object(self.fields);
        v[self.name.key] = initial(self.name.edit);
        v
    }

    /// `scheme` with every field, as the editor shows it.
    pub fn complete(&self, mut scheme: Value) -> Value {
        if let Some(o) = scheme.as_object_mut() {
            filled(self.fields, o);
            o.entry(self.name.key).or_insert_with(|| initial(self.name.edit));
        }
        scheme
    }

    /// Whether its schemes are named freely; a kind whose names are fixed has one scheme of each.
    pub fn has_names(&self) -> bool {
        !matches!(self.name.edit, Edit::Choice(_))
    }

    /// The name of a scheme.
    pub fn name_of<'a>(&self, scheme: &'a Value) -> &'a str {
        scheme[self.name.key].as_str().unwrap_or_default()
    }

    /// The schemes the project finds for the kind, by name, with the standard each comes from (`None`: shipped).
    pub fn schemes(&self, prj: &Project) -> Vec<(Value, Option<String>)> {
        let found = prj.resolved_keys().into_iter().find(|(k, _)| *k == self.kind).map(|(_, keys)| keys).unwrap_or_default();
        let mut out: Vec<(Value, Option<String>)> = found
            .into_iter()
            .filter_map(|(key, at)| {
                let item = prj.shelf(at.standard)?.item(self.kind, &key).ok()??;
                // A numbering scheme without segments only orders the tree: the shipped segments apply.
                if self.kind == "numbering_scheme" && item["segments"].is_null() {
                    return None;
                }
                Some((self.complete(item), Some(at.standard.to_string())))
            })
            .collect();
        for shipped in (self.shipped)() {
            if !out.iter().any(|(s, _)| self.name_of(s) == self.name_of(&shipped)) {
                out.push((self.complete(shipped), None));
            }
        }
        out.sort_by(|a, b| openecraft_core::model::natural_cmp(self.name_of(&a.0), self.name_of(&b.0)));
        out
    }

    /// The command and its parameters that put `scheme` into the project.
    pub fn set(&self, scheme: &Value) -> (&'static str, Value) {
        match self.command {
            Command::Fields(name) => {
                let own = self.fields.iter().chain([&self.name]).filter_map(|f| Some((f.key.to_string(), scheme.get(f.key)?.clone())));
                (name, Value::Object(own.collect()))
            }
            Command::Object { set, param, .. } => {
                let mut scheme = scheme.clone();
                // 0 says that any length is accepted, which the file says by leaving it out.
                if scheme["charset"]["max_len"] == json!(0) {
                    scheme["charset"].as_object_mut().map(|c| c.remove("max_len"));
                }
                (set, json!({ param: scheme }))
            }
        }
    }

    /// The command and its parameters that take the scheme `name` out of the project.
    pub fn remove(&self, name: &str) -> (&'static str, Value) {
        match self.command {
            Command::Fields(set) => (set, json!({ self.name.key: name, "remove": true })),
            Command::Object { remove, .. } => (remove, json!({ "name": name })),
        }
    }

    /// The file a scheme is exported to.
    pub fn to_file(&self, scheme: &Value) -> String {
        serde_json::to_string_pretty(&json!({ "scheme_kind": self.kind, "scheme": scheme })).unwrap_or_default()
    }
}

/// The kind and the scheme of a file of [`SchemeKind::to_file`].
pub fn from_file(text: &str) -> Result<(&'static SchemeKind, Value), String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let named = v["scheme_kind"].as_str().unwrap_or_default();
    let kind = kind(named).filter(|_| v["scheme"].is_object()).ok_or_else(|| openecraft_i18n::tr("The file holds no scheme").to_string())?;
    let scheme = kind.complete(v["scheme"].take());
    if !fits(kind.fields, &scheme) || !scheme[kind.name.key].is_string() {
        return Err(openecraft_i18n::tr("The file holds no scheme").to_string());
    }
    Ok((kind, scheme))
}

#[cfg(test)]
mod tests;
