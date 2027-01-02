use super::*;
use crate::builtin::testing::*;

/// A scheme of the kind with something in every field.
fn sample(k: &SchemeKind) -> Value {
    match k.kind {
        "comparison_scheme" => json!({ "name": "Handover", "kinds": [{ "kind": "device", "keys": [{ "format": "device.tag", "within": false }], "properties": ["device.description"], "added_removed": false }], "settings": false }),
        "numbering_scheme" => json!({ "kind": "symbol", "segments": [{ "key": "plant", "name": "Plant", "step": 10 }, { "key": "symbol", "name": "", "step": 1 }] }),
        "revision_index_scheme" => json!({ "name": "Rev", "elements": [{ "kind": "separator", "text": "R" }, { "kind": "counter", "characters": "", "width": 2, "filler": "0" }] }),
        "macro_update_scheme" => json!({ "name": "Drives", "macros": ["Drive*"], "pages": ["10?"], "new_version": true }),
        "parts_import_scheme" => json!({ "name": "Sample", "suppliers": ["Sample*"], "system": "TEST", "class": "12", "prefix": "SMP", "number": "{prefix}.{order}", "features": [{ "feature": "T001", "property": "part.width", "pattern": "" }], "groups": [{ "class": "12*", "group": "Signals", "subgroup": "" }] }),
        "import_scheme" => json!({ "name": "ERP", "system": "erp", "key": { "column": "Tag", "convert": "trim(value)" }, "id": { "column": "Id", "convert": "" }, "fields": [{ "field": "part", "column": "Part", "convert": "" }], "missing": "mark" }),
        "export_profile" => json!({ "name": "PLC", "exporter": "plc_variables", "language": "", "options": {}, "charset": { "extra": "_", "replacement": "_", "unicode": true, "max_len": 24, "no_leading_digit": true, "collapse": false } }),
        "workflow_bundle" => json!({ "name": "Supplier", "description": "Handover", "schemes": {} }),
        "designation_scheme" => {
            let filter = json!({ "skip_kinds": ["Pe", "DcPlus"], "trades": ["electrical", "process"], "functions": ["fn.no"], "conductors": ["wire", "bundle"] });
            let mut wires = json!({ "per": "Wire", "scheme": "Format", "format": "{page}.{n}", "prefix": "W", "start": 5, "step": 2, "digits": 3, "hidden": true });
            wires.as_object_mut().unwrap().extend(filter.as_object().unwrap().clone());
            let mut group = json!({
                "name": "Cards", "by": "device", "device": { "id": 7, "project": "p" }, "group": "Safety", "extent": "potential", "scheme": "Format",
                "format": "{page}.{n}", "prefix": "D", "start": 5, "step": 2, "digits": 3, "sub": { "scope": "page", "separator": "-" }
            });
            group.as_object_mut().unwrap().extend(filter.as_object().unwrap().clone());
            wires["groups"] = json!([group]);
            let devices = json!({ "by_format": true, "format": "letter & page & n", "letters": { "Q": "letter & n" }, "start": 3, "step": 2, "reuse": "fill_gaps", "insertion": "later", "paste": "keep", "paste_prefix": true, "not_numbered": ["terminals", "plc"] });
            json!({ "name": "Plant", "description": "Power", "wires": wires, "devices": devices, "filter": filter })
        }
        other => panic!("no sample of {other}"),
    }
}

/// Every kind goes through its command and comes back as it was edited: the fields and the command agree.
#[test]
fn a_scheme_of_every_kind_is_put_read_and_removed_by_its_fields() {
    for k in KINDS {
        let mut s = new_session();
        let scheme = k.complete(sample(k));
        let before = k.schemes(s.project().unwrap());
        let (command, args) = k.set(&scheme);
        run(&mut s, command, args).unwrap_or_else(|e| panic!("{}: {e}", k.kind));
        let name = k.name_of(&scheme).to_string();
        let find = |s: &[(Value, Option<String>)]| s.iter().find(|(v, _)| k.name_of(v) == name).cloned();
        let (read, standard) = find(&k.schemes(s.project().unwrap())).unwrap_or_else(|| panic!("{} {name}", k.kind));
        assert_eq!(read, scheme, "{}", k.kind);
        assert_eq!(standard.as_deref(), Some("general"));
        // The same scheme from its file.
        let (kind, imported) = from_file(&k.to_file(&read)).unwrap();
        assert_eq!((kind.kind, imported), (k.kind, scheme));
        let (command, args) = k.remove(&name);
        run(&mut s, command, args).unwrap_or_else(|e| panic!("{}: {e}", k.kind));
        assert_eq!(k.schemes(s.project().unwrap()), before, "{}: the shipped schemes again", k.kind);
    }
    assert!(from_file("{\"scheme_kind\": \"rocket\", \"scheme\": {}}").is_err());
    assert!(from_file("[]").is_err());
    // What the form cannot edit is refused, it would not be drawn.
    for scheme in [json!({ "name": "A", "key": "Tag" }), json!({ "name": "A", "fields": ["part"] }), json!({ "name": 1 })] {
        assert!(from_file(&json!({ "scheme_kind": "import_scheme", "scheme": scheme }).to_string()).is_err());
    }
}

/// The order of the symbol tree is kept in the numbering scheme, which has no segments of its own then.
#[test]
fn a_scheme_that_only_orders_the_tree_shows_the_shipped_segments_and_keeps_the_order() {
    let k = kind("numbering_scheme").unwrap();
    let mut s = new_session();
    let shipped = k.schemes(s.project().unwrap());
    run(&mut s, "move_symbol_tree_entry", json!({ "number": "1.40", "before": "1.10" })).unwrap();
    assert_eq!(k.schemes(s.project().unwrap()), shipped);
    let order = s.project().unwrap().numbering_schemes[0].order.clone();
    let (command, args) = k.set(&k.complete(sample(k)));
    run(&mut s, command, args).unwrap();
    assert_eq!(s.project().unwrap().numbering_schemes[0].order, order);
    let (command, args) = k.remove("symbol");
    run(&mut s, command, args).unwrap();
    assert_eq!((k.schemes(s.project().unwrap()), &s.project().unwrap().numbering_schemes[0].order), (shipped, &order));
}

/// The fields of a kind are those of its data: one the type gains is missing here until it has a field.
#[test]
fn the_fields_cover_what_a_scheme_holds() {
    fn check(kind: &str, fields: &[Field], v: &Value) {
        for (key, v) in v.as_object().unwrap() {
            let f = fields.iter().find(|f| f.key == key).unwrap_or_else(|| panic!("{kind}: no field for {key}"));
            match f.edit {
                Edit::Group(inner) | Edit::Optional(inner) => check(kind, inner, v),
                Edit::List(inner) => v.as_array().unwrap().iter().for_each(|row| check(kind, inner, row)),
                _ => {}
            }
        }
    }
    for k in KINDS {
        assert!(openecraft_core::model::standards::HELD.contains(&k.kind), "{}", k.kind);
        let mut s = new_session();
        let (command, args) = k.set(&k.complete(sample(k)));
        run(&mut s, command, args).unwrap();
        let mut item = s.project().unwrap().general_shelf().item(k.kind, k.name_of(&sample(k))).unwrap().unwrap();
        item.as_object_mut().unwrap().remove(k.name.key);
        check(k.kind, k.fields, &item);
    }
}

/// Every value a field offers is one the kind knows.
#[test]
fn every_choice_of_a_numbering_scheme_is_taken() {
    let k = kind("designation_scheme").unwrap();
    for top in k.fields {
        let Edit::Optional(fields) = top.edit else { continue };
        for f in fields {
            let values: Vec<Value> = match f.edit {
                Edit::Choice(all) => all.iter().map(|(v, _)| json!(v)).collect(),
                Edit::Choices(all) => vec![all.iter().map(|(v, _)| *v).collect()],
                _ => continue,
            };
            for v in values {
                let mut scheme = k.complete(sample(k));
                scheme[top.key][f.key] = v.clone();
                let mut s = new_session();
                let (command, args) = k.set(&scheme);
                run(&mut s, command, args).unwrap_or_else(|e| panic!("{} {v}: {e}", f.key));
                assert_eq!(k.schemes(s.project().unwrap())[0].0, scheme);
            }
        }
    }
}

#[test]
fn every_choice_of_a_group_is_taken() {
    let k = kind("designation_scheme").unwrap();
    let choices = |fields: &[Field]| -> Vec<(&'static str, &'static str)> {
        let all = fields.iter().filter_map(|f| if let Edit::Choice(all) = f.edit { Some((f.key, all)) } else { None });
        all.flat_map(|(key, all)| all.iter().map(move |(v, _)| (key, *v))).collect()
    };
    for (key, v, sub) in choices(GROUPS).into_iter().map(|(k, v)| (k, v, false)).chain(choices(SUB).into_iter().map(|(k, v)| (k, v, true))) {
        let mut scheme = k.complete(sample(k));
        let group = &mut scheme["wires"]["groups"][0];
        let at = if sub { &mut group["sub"] } else { group };
        at[key] = json!(v);
        let mut s = new_session();
        let (command, args) = k.set(&scheme);
        run(&mut s, command, args).unwrap_or_else(|e| panic!("{key} {v}: {e}"));
        assert_eq!(k.schemes(s.project().unwrap())[0].0, scheme);
    }
}
