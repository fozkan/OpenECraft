use super::*;
use crate::parts_ui::{drop_source, DropSource, PendingDrop};
use openecraft_core::geom::P;

impl App {
    /// A part was dropped onto page `page_i` at `at`.
    pub(super) fn drop_part(&mut self, ctx: &egui::Context, page_i: usize, number: String, at: P) {
        match drop_source(&self.session.prj, &self.parts_db, &number) {
            DropSource::Local => self.place_dropped(ctx, page_i, &number, at, false),
            DropSource::Catalog => {
                if let Some(p) = parts::catalog().iter().find(|p| p.number == number) {
                    self.parts_db.upsert(p.clone());
                    self.parts_db.sort();
                }
                self.place_dropped(ctx, page_i, &number, at, true);
            }
            DropSource::Server => {
                let Some(page) = self.session.prj.pages.get(page_i).map(|p| p.id) else { return };
                self.parts_ui.server.fetch(ctx, std::slice::from_ref(&number));
                self.notify(ctx, tr_fmt!("Importing {} from the parts server…", number));
                self.pending_drop = Some(PendingDrop { number, page, at, asked: Vec::new() });
            }
        }
    }

    /// An enclosure dropped into the navigator that is downloaded from the parts server
    /// first.
    pub(super) fn fetch_enclosure(&mut self, ctx: &egui::Context, drop: crate::panel_ui::PartDrop) {
        self.parts_ui.server.fetch(ctx, std::slice::from_ref(&drop.number));
        self.notify(ctx, tr_fmt!("Importing {} from the parts server…", drop.number));
        self.pending_enclosure = Some(drop);
    }

    /// An enclosure of a parts list of the editor dropped into the navigator: made as one undo step.
    pub(super) fn drop_enclosure(&mut self, ctx: &egui::Context, drop: crate::panel_ui::PartDrop) {
        if let Err(e) = drop_enclosure_step(&mut self.session, &mut self.panel_ui, &self.parts_db, &drop.number, drop.room) {
            self.panel_ui.status.clone_from(&e);
            self.notify_warning(ctx, e);
        }
    }

    /// Places a part downloaded for a drop once it is in the parts database (call
    /// every frame after the replies of the parts server).
    pub(super) fn finish_part_drop(&mut self, ctx: &egui::Context) {
        self.finish_enclosure_drop(ctx);
        let Some(pending) = self.pending_drop.clone() else { return };
        if self.parts_db.get(&pending.number).is_some() {
            // The accessories it requires and its accessory lists are downloaded too, as the command line does.
            if self.parts_ui.server.busy() {
                return;
            }
            let unknown = parts::unknown_accessories(&self.session.prj, &self.parts_db, &pending.number);
            if !unknown.is_empty() && unknown != pending.asked && !self.parts_ui.server.read_only() {
                self.parts_ui.server.fetch(ctx, &unknown);
                self.pending_drop = Some(PendingDrop { asked: unknown, ..pending });
                return;
            }
            self.pending_drop = None;
            match self.session.prj.pages.iter().position(|p| p.id == pending.page) {
                Some(page_i) => self.place_dropped(ctx, page_i, &pending.number, pending.at, true),
                None => self.notify_warning(ctx, tr_fmt!("{} was imported into the parts database; its page no longer exists", pending.number)),
            }
        } else if !self.parts_ui.server.busy() {
            self.pending_drop = None;
            self.notify_warning(ctx, tr_fmt!("{} is neither in the parts database nor on the parts server", pending.number));
        }
    }

    /// Makes an enclosure downloaded for a drop once it is in the parts database.
    fn finish_enclosure_drop(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_enclosure.clone() else { return };
        if self.parts_db.get(&pending.number).is_some() {
            self.pending_enclosure = None;
            match drop_enclosure_step(&mut self.session, &mut self.panel_ui, &self.parts_db, &pending.number, pending.room) {
                Ok(ei) => {
                    let name = self.session.prj.layout.enclosures[ei].name.clone();
                    self.notify_ok(ctx, tr_fmt!("{} imported into the parts database and added as enclosure {}", pending.number, name));
                }
                Err(e) => self.notify_warning(ctx, e),
            }
        } else if !self.parts_ui.server.busy() {
            self.pending_enclosure = None;
            self.notify_warning(ctx, tr_fmt!("{} is neither in the parts database nor on the parts server", pending.number));
        }
    }

    /// Places the main function of a local part as a new device with the part.
    fn place_dropped(&mut self, ctx: &egui::Context, page_i: usize, number: &str, at: P, imported: bool) {
        let Some(page) = self.session.prj.pages.get(page_i).map(|p| p.id) else { return };
        // The macro of its maker follows the pointer: the next click places it.
        if openecraft_core::part_macros::schematic(&self.session.prj, &self.parts_db, number).is_some() {
            return self.arm_part(ctx, number, None);
        }
        let id = match place_part_step(&mut self.session, &mut self.editor, &self.parts_db, (page_i, page), number, at) {
            Ok(id) => id,
            Err(PlaceError::NoSymbol) => return self.notify_warning(ctx, tr_fmt!("{} has no function with a symbol; assign it to a device in its properties", number)),
            Err(PlaceError::Nothing | PlaceError::Unknown) => return,
            Err(PlaceError::Refused(e)) => return self.notify_warning(ctx, e),
        };
        let tag = self.session.prj.pages[page_i].symbols.iter().find(|s| s.id == id).map(|s| s.tag.clone()).unwrap_or_default();
        let msg = if imported { tr_fmt!("{} imported into the parts database and placed as {}", number, tag) } else { tr_fmt!("{} placed as {}", number, tag) };
        self.notify_ok(ctx, msg);
        self.offer_accessories(ctx, page_i, id);
    }
}

/// Why a part was not placed.
#[derive(Debug, PartialEq)]
enum PlaceError {
    /// The part is in no list.
    Unknown,
    /// None of its functions has a symbol.
    NoSymbol,
    /// The editor placed nothing.
    Nothing,
    /// The step was refused (a stale page, the edit does not fit).
    Refused(String),
}

/// Makes the enclosure `number` an enclosure of the layout (in `room`) as one undo step named `drop_enclosure`: the
/// index of the new enclosure. A part that is no enclosure changes nothing; the panel shows the new enclosure once
/// the step is done.
fn drop_enclosure_step(session: &mut Session, panel_ui: &mut PanelUi, db: &parts::PartsDb, number: &str, room: Option<usize>) -> Result<usize, String> {
    let mut made = None;
    super::edit_copy(session, "drop_enclosure", |prj| {
        made = Some(PanelUi::drop_part_in(prj, db, number, room)?);
        Ok(())
    })?;
    let (ei, status) = made.ok_or_else(|| tr_fmt!("{} is neither in the parts database nor on the parts server", number))?;
    panel_ui.enclosure_made(ei, status);
    Ok(ei)
}

/// Places the main function of the part `number` as a new device with the part at `at` of the page at row `page.0`
/// with the id `page.1` as one undo step named `place_dropped_part`, with the symbol the part brings into the
/// library and the part of the device: the id of the new symbol. Nothing changes when the part is in no list, has no
/// symbol, the editor places nothing, or the page at row `page.0` no longer has the id `page.1`; the selection and
/// the placing settings of the editor are then as before.
fn place_part_step(session: &mut Session, editor: &mut Editor, db: &parts::PartsDb, page: (usize, u64), number: &str, at: P) -> Result<u64, PlaceError> {
    let (page_i, page_id) = page;
    if session.prj.pages.get(page_i).map(|p| p.id) != Some(page_id) {
        return Err(PlaceError::Refused(tr_fmt!("{} was imported into the parts database; its page no longer exists", number)));
    }
    let Some(part) = parts::lookup(&session.prj, Some(db), number).cloned() else { return Err(PlaceError::Unknown) };
    let kept = (editor.selection.clone(), editor.place_ctx.clone());
    let mut missed = None;
    let mut placed = None;
    let done = super::edit_copy(session, "place_dropped_part", |prj| {
        let Some((symbol, pins)) = openecraft_core::symlib::ema::part_symbol(prj, &part, None).or_else(|| openecraft_core::unplaced::part_symbol(&part)) else {
            missed = Some(PlaceError::NoSymbol);
            return Err(String::new());
        };
        let out = editor.place_part_at(prj, page_i, symbol, pins, number, at);
        placed = out.placed;
        let Some(id) = placed else {
            // The message names the symbol that lies there.
            missed = Some(out.message.map_or(PlaceError::Nothing, PlaceError::Refused));
            return Err(String::new());
        };
        parts::assign_placed_function_part(prj, db, page_i, id, number);
        Ok(())
    });
    let result = match (done, missed, placed) {
        (Ok(()), _, Some(id)) => Ok(id),
        (_, Some(missed), _) => Err(missed),
        (Err(e), ..) => Err(PlaceError::Refused(e)),
        (Ok(()), None, None) => Err(PlaceError::Nothing),
    };
    if result.is_err() {
        (editor.selection, editor.place_ctx) = kept;
    }
    result
}

#[cfg(test)]
mod tests;
