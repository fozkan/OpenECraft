use crate::macro_class::MacroClassExt;
use crate::macros::MacroExt;
use super::*;
use crate::macros::Macro;
use crate::model::Project;

/// A window macro file with the drawings `variants` (representation type, number and content).
fn file(variants: &[(u32, u32, String)]) -> Vec<Variant> {
    let drawing = |(kind, id, content): &(u32, u32, String)| {
        format!(r#"<MacroVariant MacroFuncType="{kind}" VariantId="{id}" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/><O4><O26>{content}</O26></O4></MacroVariant>"#)
    };
    let text = variants.iter().map(drawing).collect::<String>();
    ema::decode(&format!(r#"<EplanPxfRoot Name="Motor" Type="WindowMacro">{text}</EplanPxfRoot>"#)).unwrap()
}

/// A contact of the device `tag` that shows its function text "Fan".
fn contact(object: u32, tag: &str, x: u32) -> String {
    format!(
        r#"<O17 A1="17/{object}" A185="{object}" A1261="0" A1262="13" A1263="0"><P11 P20006="{tag}" P20011="en_US@Fan;" P20100_1="F.1"/><S61x183 A1061="1"/><S40x1201 A762="{x}/-8"/><S53x5 A771="20011" A501="4/2"/></O17>"#
    )
}

/// A placeholder object with the variables `Text;Part` that has the value sets Pump and Fan and assigns `bindings`
/// (object, property, index and expression).
fn placeholder(name: &str, bindings: &[(&str, &str, &str, &str)]) -> String {
    let binding = |(object, property, index, value): &(&str, &str, &str, &str)| {
        let value = value.replace('<', "&lt;").replace('>', "&gt;");
        format!(r#"<S109x1895 R1906="{object}"><S115x1904 A1911="{property}" A1912="{index}" A1913="{value}"/></S109x1895>"#)
    };
    format!(
        r#"<O106 A1="106/1" A1892="{name}" A1896="Function text;Part"><P11 P19301="Fan"/><S114x1894 A2011="Pump" A2012="en_US@Pump;P.1"/><S114x1894 A2011="Fan" A2012="Fan;F.1"/><S114x1894 A2011="None" A2012=";"/>{}</O106>"#,
        bindings.iter().map(binding).collect::<String>()
    )
}

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn sole(variants: &[Variant]) -> Macro {
    let mut found = eplan_macros(variants);
    assert_eq!(found.len(), 1, "{:?}", found.iter().map(|m| &m.name).collect::<Vec<_>>());
    let m = found.remove(0);
    assert_eq!(m.problems(&Project::default()), [""; 0]);
    m
}

/// The function text, the part and the free texts the macro gives with `given`.
fn shown(m: &Macro, given: &[(&str, &str)]) -> (String, String, Vec<String>) {
    let clip = m.placed(&Project::default(), &values(given)).unwrap().clip;
    let s = clip.symbols.iter().find(|s| s.tag == "-K1").unwrap();
    let part = clip.devices.get(s.tag.as_str()).and_then(|d| d.parts.first()).map(|p| p.number.clone()).unwrap_or_default();
    (s.function_text.clone(), part, clip.texts.iter().map(|t| t.text.clone()).collect())
}

fn texts_of(clip: &Clip) -> Vec<&str> {
    clip.symbol_defs.iter().flat_map(|u| &u.prims).filter_map(|p| if let Prim::Text { text, .. } = p { Some(text.as_str()) } else { None }).collect()
}

#[test]
fn the_variants_of_a_representation_type_are_one_macro() {
    // The multi-line drawings A to D, B with two devices, one single-line drawing and a 3D one.
    let mut drawings: Vec<_> = (0..4).map(|i| (1, i, contact(1, "-K1", 8 * (i + 1)))).collect();
    drawings[1].2.push_str(&contact(2, "-K2", 40));
    drawings.push((2, 0, contact(1, "-K1", 8)));
    drawings.push((10, 0, String::new()));
    let v = file(&drawings);
    let m = sole(&v);
    assert_eq!((m.name.as_str(), m.is_class()), ("Motor (1)", false));
    let variant = &m.parameter_list()[0];
    assert_eq!((variant.name.as_str(), &variant.values[..]), ("variant", &["A", "B", "C", "D"].map(String::from)[..]));
    for (name, x) in [("A", 0), ("C", 2), ("D", 3)] {
        let clip = m.drawn(name).unwrap().resolve(&Values::new());
        assert_eq!((clip.symbols.len(), clip.symbols[0].tag.as_str(), &clip.symbols[0].sym), (1, "-K1", &v[x].symbol.key), "{name}");
    }
    assert_eq!(m.drawn("B").unwrap().clip.symbols.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["-K1", "-K2"]);
}

#[test]
fn a_file_with_one_drawing_gives_what_it_gave_before() {
    let one = file(&[(1, 0, contact(1, "-K1", 8))]);
    assert_eq!(eplan_macros(&one), []);
    let two = file(&[(1, 2, contact(1, "-K1", 8) + &contact(2, "-K2", 40))]);
    assert_eq!(eplan_macros(&two), [eplan_window(&two[0]).unwrap()]);
    // A variant with nothing the placeholder object could write here stays one as well.
    let unknown = file(&[(1, 0, contact(1, "-K1", 8) + &contact(2, "-K2", 40) + &placeholder("Load", &[("17/1", "20038", "", "<Part>")]))]);
    assert_eq!(eplan_macros(&unknown), [eplan_window(&unknown[0]).unwrap()]);
    assert!(unknown[0].warnings.iter().any(|w| w.contains("20038 of 17/1")), "{:?}", unknown[0].warnings);
}

#[test]
fn the_plc_channels_of_a_card_stay_symbols() {
    let channel = |pin: u32| {
        format!(
            r#"<O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="GND"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17>
<O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="1" A1383="2" A185="{pin}"><S61x183 A1061="1"/><P11 P20405="BOOL" P20407="Channel {pin}"/></O17>"#
        )
    };
    let v = file(&[(1, 0, channel(1)), (1, 1, channel(2))]);
    assert!(v.iter().all(|v| v.symbol.plc_channel.is_some()));
    assert_eq!(eplan_macros(&v), []);
}

#[test]
fn the_value_sets_of_a_placeholder_object_are_the_combinations_of_the_macro() {
    let bindings = [("17/1", "20011", "", "<Function text>"), ("17/1", "20100", "1", "<Part>"), ("30/1", "511", "", "Load: <Function text>")];
    let text = r#"<O30 A1="30/1" A511="Load: Fan" A501="10/-20"/>"#;
    for more in ["", &contact(2, "-K2", 40)] {
        let v = file(&[(1, 0, contact(1, "-K1", 8) + more + text + &placeholder("Load", &bindings))]);
        assert!(texts_of(&window(&v[0]).clip).contains(&"Load: Fan"));
        let m = sole(&v);
        assert_eq!(m.name, "Motor (1)");
        assert_eq!(m.parameters.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["load", "function_text", "part_2"]);
        assert_eq!((m.parameters[0].default.as_deref(), m.parameters[0].values.len()), (Some("Fan"), 3));
        assert_eq!(m.combinations[0].values, values(&[("load", "Pump"), ("function_text", "Pump"), ("part_2", "P.1")]));
        // Without a value it is as it was saved.
        let row = |text: &str, part: &str| (text.to_string(), part.to_string(), vec![format!("Load: {text}")]);
        assert_eq!(shown(&m, &[]), row("Fan", "F.1"));
        assert_eq!(shown(&m, &[("load", "Pump")]), row("Pump", "P.1"));
        assert_eq!(shown(&m, &[("part_2", "P.1")]), row("Pump", "P.1"));
        assert_eq!(shown(&m, &[("load", "None")]), row("", ""));
        assert_eq!(m.value_sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Pump", "Fan", "None"]);
        assert_eq!(m.placed(&Project::default(), &m.value_sets[0].values), m.placed(&Project::default(), &values(&[("load", "Pump")])));
        assert!(m.placed(&Project::default(), &values(&[("load", "Pump"), ("part_2", "F.1")])).is_err());
        // The symbol draws the function text it has, no longer the one saved; that of the other device stays.
        assert_eq!(texts_of(&m.clip).iter().filter(|t| **t == "Fan").count(), usize::from(!more.is_empty()));
        let fields = m.clip.symbol_defs.iter().flat_map(|u| &u.prims).filter(|p| matches!(p, Prim::Field { kind: FieldKind::FunctionText, .. })).count();
        assert_eq!(fields, 1);
        // The free text is where the symbol drew it: its baseline is the same.
        let t = &m.clip.texts[0];
        let drawn = v[0].bound_texts.iter().find(|b| b.place.0 == "30/1").unwrap();
        let Prim::Text { pos, size, .. } = &drawn.prim else { panic!() };
        let below = |v| crate::draw::baseline(v) * size;
        assert!((t.pos.y + below(t.valign) - pos.y - below(VAnchor::Middle)).abs() < 1e-3 && t.pos.x == pos.x);
    }
}

#[test]
fn a_text_a_value_set_leaves_blank_shows_in_the_others() {
    let drawn = contact(1, "-K1", 8).replace(r#" P20011="en_US@Fan;""#, "");
    let blank = placeholder("Load", &[("17/1", "20011", "0", "<Function text>")]).replace(r#"P19301="Fan""#, r#"P19301="None""#);
    let v = file(&[(1, 0, drawn + &blank)]);
    assert_eq!(texts_of(&window(&v[0]).clip), [""; 0]);
    let m = sole(&v);
    assert!(m.clip.symbol_defs[0].prims.iter().any(|p| matches!(p, Prim::Field { kind: FieldKind::FunctionText, .. })));
    assert_eq!((shown(&m, &[]).0, shown(&m, &[("load", "Pump")]).0), (String::new(), "Pump".to_string()));
}

#[test]
fn every_variant_keeps_its_own_assignments() {
    let of = |bindings: &[(&str, &str, &str, &str)]| contact(1, "-K1", 8) + &placeholder("Load", bindings);
    let v = file(&[
        (1, 0, of(&[("17/1", "20011", "", "<Function text>")])),
        (1, 1, contact(1, "-K1", 8)),
        (1, 2, of(&[("17/1", "20011", "", "M <Function text>"), ("17/1", "20100", "1", "<Part>")])),
        (1, 3, of(&[("17/1", "20011", "", "<Function text>")])),
    ]);
    let m = sole(&v);
    // The same placeholder object in every drawing is one choice.
    assert_eq!((m.parameters.len(), m.combinations.len()), (3, 3));
    let pump = |variant: &str| {
        let (text, part, _) = shown(&m, &[("load", "Pump"), ("variant", variant)]);
        (text, part)
    };
    let row = |text: &str, part: &str| (text.to_string(), part.to_string());
    assert_eq!([pump("A"), pump("B"), pump("C"), pump("D")], [row("Pump", ""), row("", ""), row("M Pump", "P.1"), row("Pump", "")]);
    // The drawing without the placeholder object shows the text it was saved with.
    assert_eq!(texts_of(&m.drawn("B").unwrap().clip), ["Fan"]);
}

#[test]
fn placeholder_objects_without_a_name_are_chosen_apart() {
    // The same table of values, saved with another value set.
    let other = placeholder("", &[("17/2", "20100", "1", "<Part>")]).replace(r#"P19301="Fan""#, r#"P19301="Pump""#);
    let v = file(&[(1, 0, contact(1, "-K1", 8) + &contact(2, "-K2", 40) + &placeholder("", &[("17/1", "20100", "1", "<Part>")]) + &other)]);
    let m = sole(&v);
    let names: Vec<&str> = m.parameters.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["value_set", "function_text", "part_2", "value_set_2", "function_text_2", "part_3"]);
    assert_eq!(m.combinations.len(), 9);
    let parts = |given: &[(&str, &str)]| {
        let clip = m.placed(&Project::default(), &values(given)).unwrap().clip;
        ["-K1", "-K2"].map(|tag| clip.devices[tag].parts[0].number.clone())
    };
    assert_eq!(parts(&[]), ["F.1", "P.1"]);
    assert_eq!(parts(&[("value_set", "Pump"), ("value_set_2", "Fan")]), ["P.1", "F.1"]);
    assert_eq!(m.value_sets[3].name, "value_set_2: Pump");
}

#[test]
fn placeholder_objects_of_one_name_are_one_choice_when_they_were_saved_alike() {
    let of = |selected: &str| {
        let other = placeholder("Load", &[("17/2", "20100", "1", "<Part>")]).replace(r#"P19301="Fan""#, &format!(r#"P19301="{selected}""#));
        sole(&file(&[(1, 0, contact(1, "-K1", 8) + &contact(2, "-K2", 40) + &placeholder("Load", &[("17/1", "20100", "1", "<Part>")]) + &other)]))
    };
    assert_eq!((of("Fan").combinations.len(), of("Pump").combinations.len()), (3, 9));
}

#[test]
fn further_properties_of_a_function_and_its_automatic_text_follow() {
    let drawn = contact(1, "-K1", 8).replace(r#"A771="20011""#, r#"A771="20031""#).replace("P20011=", r#"P20031="en_US@Fan;" P20011="#);
    let bindings = [("17/1", "20011", "", "<Function text>"), ("17/1", "20024", "", "<Part>"), ("17/1", "20027", "", "<Part> A")];
    let m = sole(&file(&[(1, 0, drawn + &placeholder("Load", &bindings))]));
    assert_eq!(texts_of(&m.clip).iter().filter(|t| **t == "Fan").count(), 0);
    let clip = m.placed(&Project::default(), &values(&[("load", "Pump")])).unwrap().clip;
    let s = &clip.symbols[0];
    assert_eq!(s.function_text, "Pump");
    let value = |key: &str| s.values.get(key).map(String::as_str);
    assert_eq!((value("function.mounting_site"), value("function.technical")), (Some("P.1"), Some("P.1 A")));
}

#[test]
fn more_value_sets_than_a_macro_can_combine_leave_the_rest_as_saved() {
    let many = |name: &str| {
        let sets: String = (0..30).map(|i| format!(r#"<S114x1894 A2011="{i}" A2012="{name}{i};{i}"/>"#)).collect();
        placeholder(name, &[("17/1", if name == "one" { "20011" } else { "20100" }, "", "<Function text>")]).replace("<S114x1894", &format!("{sets}<S114x1894"))
    };
    // One that writes nothing here takes no place.
    let idle = many("idle").replace("20100", "20038");
    let m = sole(&file(&[(1, 0, contact(1, "-K1", 8) + &idle + &many("one") + &many("two"))]));
    assert_eq!(m.combinations.len(), 93);
    assert!(m.parameters.iter().all(|p| p.name != "two"));
}

#[test]
fn the_text_of_an_assignment_is_read_as_eplan_writes_it() {
    let p = Placeholder { object: String::new(), name: String::new(), selected: String::new(), variables: vec!["A".into(), "Function text".into()], sets: Vec::new(), bindings: Vec::new() };
    let names = ["a".to_string(), "b".to_string()];
    for (text, told) in [
        ("<A>", "a"),
        ("A", "a"),
        ("A<A>:<Function text>B", r#""A" & a & ":" & b & "B""#),
        ("<Function text[20,1]>", "b"),
        ("<<A>> \"<A>\"", r#""<A> \"" & a & "\"""#),
        ("<C> < B", r#""<C> < B""#),
    ] {
        assert_eq!(expression(&p.pieces(text), &names), told, "{text}");
    }
}

#[test]
fn names_of_parameters_are_words_and_letters_go_past_z() {
    let mut taken = BTreeSet::new();
    let names: Vec<String> = ["Größe [mm]", "part", "variant", "if", "2 pole", "", "größe mm"].iter().map(|n| free_name(n, "value", &mut taken)).collect();
    assert_eq!(names, ["groesse_mm", "part_2", "variant_2", "if_2", "v_2_pole", "value", "groesse_mm_2"]);
    assert_eq!([0, 25, 26, 53].map(letter), ["A", "Z", "A1", "B2"]);
}
