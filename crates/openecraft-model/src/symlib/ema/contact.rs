//! Default SPECIAL contact forms measured on pp. 1–2 of EPLAN's 2007 IEC symbol
//! overview. The EK1100 reference fixes the insertion point at the ring centre.
//! The device connection points 391 and 392 of newer macros (Festo, EPLAN 2025) are
//! not in that overview: they get the single pin and the form of 17, the two-sided 393 the
//! two pins and the form of 22. Single connection
//! points of the IEC symbol library ([`iec_point`]) get a pin at their insertion point, its
//! two-sided plug contacts one for their outer side.
use super::*;

/// Variants E–H mirror A–D about the local Y axis.
fn axis(orientation: &str) -> Option<P> {
    Some(match orientation {
        "0" | "4" => p(0., 1.),
        "1" | "7" => p(-1., 0.),
        "2" | "6" => p(0., -1.),
        "3" | "5" => p(1., 0.),
        _ => return None,
    })
}

pub(super) fn decode(el: &Element, f: Frame, id: &str, orientation: &str, target: &mut UserSymbol) -> bool {
    let Some(axis) = axis(orientation) else { return false };
    let bus_plug = matches!(id, "34" | "37");
    let dual = matches!(id, "22" | "393");
    if !matches!(id, "13" | "17" | "20" | "34" | "35" | "37" | "22" | "40" | "391" | "392" | "393") {
        return false;
    }
    let raw = el.attribute("A185").unwrap_or("");
    let mut labels: Vec<_> = raw.split(';').map(str::trim).collect();
    let logic = el.child("S61x183");
    let overrides: Vec<_> = logic.into_iter().flat_map(|s| s.all("S16x1062")).collect();
    let has_pins = if dual {
        // The two ends share one designation. Do not invent an ordering if the
        // export supplies conflicting names.
        let common = labels.iter().copied().find(|s| !s.is_empty()).unwrap_or("");
        let valid = labels.len() == 2 && labels.iter().all(|s| s.is_empty() || *s == common) && (!common.is_empty() || overrides.len() == 2);
        if valid {
            labels.fill(common);
        }
        valid
    } else {
        labels.len() == 1 && one_point(el)
    };
    let color = Some([255, 0, 255]);
    let outer = if id == "40" { 8. } else { 4. };
    let at = |along: f32, side: f32| f.at(axis * along + p(axis.y, -axis.x) * side);
    let stroke = |pts: Vec<P>, closed, fill| Prim::Path { pts, closed, fill, width: 0.25, color, dashed: false, paint: Default::default() };
    target.prims.push(Prim::Circle { c: f.origin, r: 1., fill: false, color, width: 0.0, dashed: false, paint: Default::default() });
    if bus_plug {
        // Ring, short stem, plug and semicircular socket (table forms 34 and 37).
        target.prims.push(stroke(vec![at(1., 0.), at(1.5, 0.)], false, false));
        target.prims.push(stroke(vec![at(1.5, -0.5), at(1.5, 0.5), at(3., 0.5), at(3., -0.5)], true, true));
        let arc = (0..=16)
            .map(|i| {
                let (s, c) = (std::f32::consts::PI * i as f32 / 16.).sin_cos();
                at(3. + s, c)
            })
            .collect();
        target.prims.push(stroke(arc, false, false));
    } else {
        target.prims.push(stroke(vec![at(1., 0.), at(outer, 0.)], false, false));
    }
    if dual {
        target.prims.push(stroke(vec![at(-1., 0.), at(-2., 0.)], false, false));
    }
    if !has_pins {
        return false;
    }
    for (i, label) in labels.iter().enumerate() {
        let along = if i == 0 { outer } else { -2. };
        target.pins.push(UserPin { pos: at(along, 0.), label: pin_label(el, label, id == "40"), internal: false, ..Default::default() });
    }
    if !el.all("S53x5").any(|field| matches!(field.attribute("A771"), Some("20039" | "20029")) && field.attribute("A501").is_some()) {
        if let Some(text) = el.attribute("A186").filter(|s| !s.contains(';') && !s.is_empty()) {
            target.prims.push(Prim::Text {
                pos: at(-1.5, 0.),
                text: text.into(),
                size: 1.5,
                anchor: Anchor::Center,
                color: Some([0, 0, 255]),
                angle: None,
                width_factor: 1.0,
            });
        }
    }
    true
}

/// Whether the logic of a function (`S61x183`) gives it one connection point.
fn one_point(el: &Element) -> bool {
    let logic = el.child("S61x183");
    let overrides: Vec<_> = logic.into_iter().flat_map(|s| s.all("S16x1062")).collect();
    overrides.len() <= 1
        && logic.is_some_and(|s| {
            s.attribute("A1061") == Some("1") || s.attribute("A1063") == Some("1") || overrides.first().is_some_and(|p| p.attribute("A161") == Some("1"))
        })
}

/// Whether the logic of a function gives it no connection point at all.
pub(super) fn no_point(el: &Element) -> bool {
    el.child("S61x183").is_some_and(|s| s.attribute("A1061") == Some("0") && s.attribute("A1063") != Some("1") && s.all("S16x1062").next().is_none())
        && el.attribute("A185").unwrap_or("").trim().is_empty()
}

/// The name of a connection point `label` with the plug of its function; a point of a
/// plug without a name of its own takes the plug's (`own_plug`, form 40, or the
/// designation `.` of Siemens' macros) or none.
fn pin_label(el: &Element, label: &str, own_plug: bool) -> String {
    let connector = plug(el);
    if label == "." {
        connector.to_owned()
    } else if connector.is_empty() {
        label.to_owned()
    } else if label.is_empty() && own_plug {
        connector.to_owned()
    } else if label.is_empty() {
        String::new()
    } else {
        format!("{connector}.{label}")
    }
}

/// A PLC connection point (function category 300) or device connection point (1302) of
/// the IEC symbol library with one connection, such as the L+, M and SH points of
/// Siemens' ET 200SP macros. Its master is not in the macro: the pin is at the insertion
/// point, where EPLAN's symbols have their first connection point, in a small ring.
pub(super) fn iec_point(el: &Element, f: Frame, target: &mut UserSymbol) -> bool {
    if el.attribute("A1381") == Some("1400") {
        return iec_plug(el, f, target);
    }
    if !matches!(el.attribute("A1381"), Some("300" | "1302")) || !one_point(el) {
        return false;
    }
    let raw = el.attribute("A185").unwrap_or("");
    if raw.contains(';') {
        return false;
    }
    target.prims.push(Prim::Circle { c: f.origin, r: 1., fill: false, color: Some([255, 0, 255]), width: 0.0, dashed: false, paint: Default::default() });
    target.pins.push(UserPin { pos: f.origin, label: pin_label(el, raw.trim(), false), internal: false, ..Default::default() });
    true
}

/// A two-sided contact of a plug (function category 1400) of the IEC symbol library, as the
/// sockets and pins of Festo's servo drives: its outer connection point (`2:1`) is a pin at
/// the insertion point. Its inner one (`2:1i`, the same designation with an `i`) faces the
/// inside of the device, which the macro does not wire, so it gets no pin of its own: the
/// contact is drawn as a ring with a stem 4 mm along the axis of its orientation.
fn iec_plug(el: &Element, f: Frame, target: &mut UserSymbol) -> bool {
    let Some(axis) = el.attribute("A1263").and_then(axis) else { return false };
    let overrides = el.child("S61x183").into_iter().flat_map(|s| s.all("S16x1062")).count();
    let labels: Vec<_> = el.attribute("A185").unwrap_or("").split(';').map(str::trim).collect();
    let [a, b] = labels[..] else { return false };
    let outer = if a.strip_suffix('i') == Some(b) {
        b
    } else if b.strip_suffix('i') == Some(a) {
        a
    } else {
        return false;
    };
    if outer.is_empty() || overrides != 2 {
        return false;
    }
    let color = Some([255, 0, 255]);
    let end = f.at(axis * 4.);
    target.prims.push(Prim::Circle { c: f.origin, r: 1., fill: false, color, width: 0.0, dashed: false, paint: Default::default() });
    target.prims.push(Prim::Path { pts: vec![f.at(axis), end], closed: false, fill: false, width: 0.25, color, dashed: false, paint: Default::default() });
    target.pins.push(UserPin { pos: f.origin, label: pin_label(el, outer, false), internal: false, ..Default::default() });
    true
}
