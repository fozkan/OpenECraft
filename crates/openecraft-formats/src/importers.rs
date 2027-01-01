//! The built-in importers as registry entries ([`Importer`]): project files of other
//! programs that are opened as a project of their own. The front ends offer them next
//! to the importers of plugins.

use crate::eplan_symbols;
use crate::ext::{Imported, Importer, Merger, Registry, MANUFACTURERS};
use crate::params::{optional, Kind, Param};
use openecraft_core::exporters::missing_words;
use openecraft_i18n::tr_const;

const FIT: Param = optional("fit", Kind::Bool, tr_const!("Scale sheets whose drawing is larger than the drawing area of the page down to fit"));

const ROOMS: Param = optional("rooms", Kind::Bool, tr_const!("Build the floor plans of the sheets as a building with levels and rooms in the layout, with their doors and devices; such a sheet becomes the installation plan page of its level"));
const PLAN_SCALE: Param = optional("plan_scale", Kind::Num, tr_const!("Scale of the floor plans, 1 : n (default: what a text of the sheet says, such as M 1:50, else 50)"));

/// Given by the host, so it has no help text.
const MAKERS: Param = optional(MANUFACTURERS, Kind::Object, "");

/// The built-in importers.
pub fn builtin() -> Vec<Importer> {
    let mut reg = Registry::default();
    reg.importer_with("epr", tr_const!("Elektroplanung project (.epr)"), &["epr"], vec![FIT, ROOMS, PLAN_SCALE], |bytes, a| {
        let options = crate::epr::Options { fit: a.flag("fit"), rooms: a.flag("rooms"), plan_scale: a.num("plan_scale").unwrap_or(0.0) };
        crate::epr::import_with(bytes, options).map(|i| Imported { project: i.project, left_out: i.left_out })
    })
    .notes(crate::epr::notes);
    reg.importer_with("epj", tr_const!("EPLAN project export (.epj)"), &["epj"], vec![MAKERS], |bytes, a| {
        let makers = a.value(MANUFACTURERS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        crate::epj::import_with(bytes, &makers).map(|i| Imported { project: i.project, left_out: i.left_out })
    });
    reg.importer_with("visio", tr_const!("Visio drawing (.vsdx, .vdx)"), &["vsdx", "vdx"], vec![FIT], |bytes, a| {
        let options = crate::visio::Options { fit: a.flag("fit") };
        crate::visio::import_with(bytes, options).map(|i| Imported { project: i.project, left_out: i.left_out })
    });
    reg.importers
}

const SYSTEM: Param = optional("system", Kind::Str, tr_const!("Name of the system the IDs of the file belong to, e.g. erp (default: csv)"));

/// The built-in imports into the open project.
pub fn mergers() -> Vec<Merger> {
    let mut reg = Registry::default();
    reg.merger("device_list", tr_const!("Device list (.csv): tag, ID, description, part"), &["csv"], vec![SYSTEM], |bytes, a| {
        openecraft_core::interchange::device_csv(&String::from_utf8_lossy(bytes), a.str("system").filter(|s| !s.trim().is_empty()).unwrap_or("csv"))
    });
    reg.own_merger("missing_words", tr_const!("Missing words with their translations (.csv, .xlsx)"), &["csv", "xlsx"], vec![], |prj, _, bytes, _| missing_words::propose(prj, bytes), |prj, _, proposal, _| {
        missing_words::apply(prj, proposal);
        Ok(())
    });
    reg.own_merger("eplan_symbols", tr_const!("EPLAN symbol library (.esl, .epj)"), &["esl", "epj"], vec![], |prj, _, bytes, _| eplan_symbols::propose(prj, bytes), |prj, _, proposal, _| {
        eplan_symbols::apply(prj, proposal);
        Ok(())
    });
    reg.mergers
}

#[cfg(test)]
mod tests;
