use super::*;
use crate::analysis::Analysis;
use crate::model::wiring::WireLabel;

fn labelled(core: &str, label: WireLabel) -> Project {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 10, a: p(40., 40.), b: p(80., 40.), core: core.into(), labels: vec![label], ..Default::default() });
    prj
}

#[test]
fn a_label_with_a_width_wraps_its_text_and_its_box_takes_the_lines() {
    let prj = labelled("BN BU GNYE", WireLabel { width: 6.0, ..Default::default() });
    let an = Analysis::build(&prj);
    let l = &placed_wire_labels(&prj, (&an.netlist, &an.open), 0)[0];
    assert!(l.lines.len() > 1, "{:?}", l.lines);
    assert_eq!(l.lines.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" "), "BN BU GNYE");
    let r = l.bounds();
    assert!((r.width() - 6.0).abs() < 0.01);
    assert!(r.height() > 2.0 * l.style.size);
}

#[test]
fn an_empty_or_hidden_label_is_a_field_but_is_not_drawn() {
    let prj = labelled("", WireLabel::default());
    let an = Analysis::build(&prj);
    assert!(placed_wire_labels(&prj, (&an.netlist, &an.open), 0).is_empty());
    let all = all_wire_labels(&prj, (&an.netlist, &an.open), 0, None);
    assert_eq!(all.len(), 1);
    assert!(!all[0].visible && all[0].bounds().width() > 0.0);
    let mut hidden = WireLabel::default();
    hidden.text.hidden = true;
    let prj = labelled("BN", hidden);
    let an = Analysis::build(&prj);
    assert!(placed_wire_labels(&prj, (&an.netlist, &an.open), 0).is_empty());
}

#[test]
fn a_label_without_width_or_style_is_saved_as_before() {
    let json = serde_json::to_value(WireLabel::default()).unwrap();
    assert!(json.get("width").is_none() && json.get("text").is_none(), "{json}");
    let wide = labelled("BN", WireLabel { width: 5.0, ..Default::default() });
    assert_eq!(Project::from_json(&wide.to_json()).unwrap().pages[0].wires[0].labels[0].width, 5.0);
}

/// A label takes the text style of its layer, in its box too (roadmap 1.23).
#[test]
fn a_label_follows_the_text_style_of_its_layer() {
    let mut label = WireLabel { width: 6.0, ..Default::default() };
    label.text.layer = "L".into();
    let mut prj = labelled("BN BU GNYE", label);
    let first = |prj: &Project| {
        let an = Analysis::build(prj);
        placed_wire_labels(prj, (&an.netlist, &an.open), 0).remove(0)
    };
    let before = first(&prj);
    prj.layers.push(crate::model::graphics::Layer { name: "L".into(), visible: true, print: true, text_size: 5.0, text_bold: true, ..Default::default() });
    let after = first(&prj);
    assert_eq!((after.style.size, after.style.bold, after.style.italic), (5.0, true, false));
    assert!(after.lines.len() >= before.lines.len() && after.bounds().height() > before.bounds().height());
}
