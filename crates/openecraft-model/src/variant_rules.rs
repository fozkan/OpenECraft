//! Variants chosen by rule (roadmap 4.4): which variant of a part a device takes by
//! `Part::variant_rule`, an expression of the format language read at the device.

use crate::block_format::{describe, evaluate_text};
use crate::model::Project;
use crate::parts::{find_part, replace_row, PartRole, PartsDb};
use openecraft_i18n::tr_fmt;

/// The part to take when `number` is selected for device `tag` (roadmap 4.4): the variant of it
/// whose rule holds at the device (`Part::variant_rule`), else `number` itself. Refused when a
/// rule cannot be read or those of several variants hold.
pub fn by_rule(prj: &Project, db: Option<&PartsDb>, tag: &str, number: &str) -> Result<String, String> {
    let own = prj.parts.iter().filter(|p| p.variant_of == number);
    let stored = db.into_iter().flat_map(|d| d.summaries().iter().filter(|s| s.variant_of == number && !prj.parts.iter().any(|p| p.number == s.number)).map(|s| d.whole(s)));
    let object = crate::properties::Object::Device(tag.to_string());
    let mut fitting: Vec<&str> = Vec::new();
    for v in own.chain(stored).filter(|v| !v.variant_rule.trim().is_empty()) {
        let failed = |e: String| tr_fmt!("The rule of the variant {} fails at {}: {}", v.number, tag, e);
        match evaluate_text(prj, &object, &v.variant_rule).map_err(|e| failed(describe(&v.variant_rule, &e)))?.value {
            openecraft_base::format_lang::Value::Error(e) => return Err(failed(e)),
            value if value.truth() => fitting.push(&v.number),
            _ => {}
        }
    }
    match fitting[..] {
        [] => Ok(number.to_string()),
        [one] => Ok(one.to_string()),
        _ => Err(tr_fmt!("The rules of several variants of {} hold at {}: {}", number, tag, fitting.join(", "))),
    }
}

/// What [`select_variants`] did: the parts it replaced (device, before, after) and why it left others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VariantChoice {
    pub changed: Vec<(String, String, String)>,
    pub problems: Vec<String>,
}

/// Gives the devices `tags` the variants whose rules hold now ([`by_rule`]), the base where none does.
/// A variant without a rule was chosen by hand and stays. The rows keep their id, quantity and
/// accessories ([`replace_row`]).
pub fn select_variants(prj: &mut Project, db: &PartsDb, tags: &[String], required: bool) -> VariantChoice {
    prj.settle_part_refs();
    let mut out = VariantChoice::default();
    // The variants and their bases: the rows of other parts need no search of the database.
    let mut family = std::collections::HashSet::new();
    for p in prj.parts.iter().chain(db.summaries()).filter(|p| !p.variant_of.is_empty()) {
        family.insert(p.number.clone());
        family.insert(p.variant_of.clone());
    }
    for tag in tags {
        let rows = prj.devices.get(tag).map(|d| d.parts.clone()).unwrap_or_default();
        for r in rows.iter().filter(|r| r.role != PartRole::Accessory && family.contains(&r.number)) {
            let Some(part) = find_part(prj, Some(db), &r.number) else { continue };
            if !part.variant_of.is_empty() && part.variant_rule.trim().is_empty() {
                continue;
            }
            let base = if part.variant_of.is_empty() { r.number.clone() } else { part.variant_of.clone() };
            let done = by_rule(prj, Some(db), tag, &base).and_then(|new| {
                if new == r.number {
                    return Ok(());
                }
                replace_row(prj, db, tag, r.id, &new, required)?;
                out.changed.push((tag.clone(), r.number.clone(), new));
                Ok(())
            });
            out.problems.extend(done.err());
        }
    }
    out
}
