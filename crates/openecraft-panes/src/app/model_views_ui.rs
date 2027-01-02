//! The settings of the views of a 3D model view page in the Properties pane: the list of its
//! views, a view (direction, scale, doors, line-up, section, explosion, title, visibility,
//! gaps, tags, overall dimensions, crop), a dimension of a view, and page defaults.

use super::mounting_views_ui::{
    below_height, default_button, dimension_card_for, for_all, gap_summary, gaps, header, mm, name, name_height, overall_summary_of, overalls, page_options_for, plate_height, rows, tag_summary_of, tags,
    title_color, title_name, Above, Ask, PageShows, Tags, BOX, FIELDS,
};
use openecraft_core::model::{Axis3, DimRef, DimSide, FaceView, MountingDefaults, Page, PageKind, Project, SectionPlane, ViewDir, ViewPlace};
use openecraft_core::render::{face_dims, model_views};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table};
use openecraft_ui::ui_kit::fold_group;

/// The selectable `(dir, doors_closed, label)` entries shared by the Properties `Direction`
/// picker and the `Add view` menus so both always match.
fn view_choices() -> [(ViewDir, bool, &'static str); 10] {
    [
        (ViewDir::Front, false, tr(ViewDir::Front.title())),
        (ViewDir::Front, true, tr("Front (doors closed)")),
        (ViewDir::DoorInside, false, tr(ViewDir::DoorInside.title())),
        (ViewDir::Back, false, tr(ViewDir::Back.title())),
        (ViewDir::Left, false, tr(ViewDir::Left.title())),
        (ViewDir::Right, false, tr(ViewDir::Right.title())),
        (ViewDir::Top, false, tr(ViewDir::Top.title())),
        (ViewDir::Bottom, false, tr(ViewDir::Bottom.title())),
        (ViewDir::Iso, false, tr(ViewDir::Iso.title())),
        (ViewDir::Iso, true, tr("Isometric (doors closed)")),
    ]
}

fn dir_label(dir: ViewDir, doors: bool) -> String {
    view_choices()
        .into_iter()
        .find(|(d, dr, _)| *d == dir && *dr == doors)
        .map(|(_, _, l)| l.to_string())
        .unwrap_or_else(|| if doors { format!("{} ({})", tr(dir.title()), tr("doors closed")) } else { tr(dir.title()).to_string() })
}

fn place(ui: &mut egui::Ui, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, names: [&str; 2]) {
    let mut at = views[i].at_value();
    let changed = [0, 1].map(|axis| ui.add(mm(&mut at[axis], names[axis])).changed());
    if changed.contains(&true) {
        ViewPlace::move_alone(page, views, i, at);
    }
}

fn scale(ui: &mut egui::Ui, prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize) {
    let mut s = views[i].scale_value();
    if ui.add(egui::DragValue::new(&mut s).speed(0.1).range(0.1..=1000.0).clamp_existing_to_range(false).max_decimals(1).prefix("1 : ").update_while_editing(false)).changed() {
        model_views::scale_to(prj, kind, page, views, i, s);
    }
}

/// The settings of view `i` of the 3D model view page `pg`; what the user asks for beside them.
pub fn view_card(ui: &mut egui::Ui, prj: &Project, pg: &Page, views: &mut [ViewPlace], i: usize, count: usize) -> Option<Ask> {
    let mut ask = None;
    let (kind, page) = (pg.kind, &pg.model.defaults);
    let found = model_views::view_enclosure(prj, kind, &views[i]);
    let title = found.map_or_else(|| tr("Enclosure not found").to_string(), |e| format!("{} ({})", dir_label(views[i].dir, views[i].doors), e.name));
    let several = count > 1;
    let title = if several { tr_fmt!("{} views selected", count) } else { title };
    header(ui, &title, tr("Delete view (Del)"), &mut ask);
    if several && for_all(ui, tr("Gives all of them the title, visibility, tags, gaps and overall dimensions shown here")) {
        ask = Some(Ask::All);
    }
    let before = views[i].clone();
    fold_group(ui, "modelviewcard", tr("View"), &format!("1 : {}", views[i].scale_value()), false, true, |ui| {
        view_rows(ui, prj, kind, page, views, i, several);
    });
    if views[i].dir != before.dir || views[i].enclosure != before.enclosure || views[i].lineup != before.lineup {
        let first = ViewPlace::group(views, i)[0];
        model_views::arrange(prj, kind, page, views, i, first);
    }
    let Some(e) = model_views::view_enclosure(prj, kind, &views[i]) else { return ask };
    let mut above = page.applied(&FaceView::default());
    above.tag_background = Some(page.tag_background.unwrap_or(false));
    let summary = title_name(views[i].title.as_deref().or(page.title.as_deref()));
    let title_own = views[i].title.is_some() || views[i].title_height.is_some() || views[i].below_height.is_some() || views[i].title_color.is_some();
    fold_group(ui, "modeltitle", tr("Title"), &summary, title_own, true, |ui| {
        rows(ui, "modeltitlerows", |ui| {
            let mut own = views[i].title.take();
            name(ui, &mut own, page.title.as_deref(), Above::Page, &|format| model_views::title_example(prj, pg, views, i, format));
            views[i].title = own;
            name_height(ui, &mut views[i].title_height, &above, Above::Page);
            ui.label(tr("Description"));
            let field = egui::TextEdit::singleline(&mut views[i].title_below).id_salt("modelbelow").desired_width(BOX);
            ui.add(field).on_hover_text(tr_fmt!("Written below the view; these fields are filled in: {}", FIELDS));
            ui.end_row();
            below_height(ui, &mut views[i].below_height, &above, Above::Page);
            title_color(ui, &mut views[i].title_color, above.title_color);
        });
    });
    let v = &mut views[i];
    fold_group(ui, "modelvisibility", tr("Visibility"), "", false, true, |ui| visibility(ui, v, &above));
    if ViewPlace::group(views, i).len() > 1 {
        let now = views[i].gaps;
        let mut own = now;
        let summary = gap_summary(page.applied_model(&views[i]).gaps);
        fold_group(ui, "modelgaps", tr("Group"), &summary, now != [None; 2], false, |ui| {
            rows(ui, "modelgaprows", |ui| gaps(ui, &mut own, above.gaps, Above::Page));
        });
        if own != now {
            model_views::set_gaps(prj, kind, page, views, i, own);
        }
    }
    let shown = page.applied_model(&views[i]);
    let v = &mut views[i];
    let plates = !v.hide_plates;
    if (!v.hide_tags || plates) && !v.hide_devices {
        let own = v.tag_height.is_some() || v.tag_min.is_some() || v.tag_orientation.is_some() || v.tag_background.is_some() || v.plate_height.is_some();
        fold_group(ui, "modeltags", tr("Tags"), &tag_summary_of(shown.tag_height, shown.tag_orientation), own, false, |ui| {
            rows(ui, "modeltagrows", |ui| {
                if !v.hide_tags {
                    tags(ui, Tags { height: &mut v.tag_height, least: &mut v.tag_min, orientation: &mut v.tag_orientation, background: &mut v.tag_background }, &above, Above::Page, false);
                }
                if plates {
                    plate_height(ui, &mut v.plate_height, &above, Above::Page);
                }
            });
        });
    }
    if v.overall && v.dir != ViewDir::Iso {
        let own = [&v.overall_width, &v.overall_height].iter().any(|o| o.side.is_some() || o.offset.is_some());
        fold_group(ui, "modeloverall", tr("Overall dimensions"), &overall_summary_of(&shown.overall_width, &shown.overall_height), own, false, |ui| {
            rows(ui, "modeloverallrows", |ui| overalls(ui, &mut v.overall_width, &mut v.overall_height, &above, Above::Page));
        });
    }
    if !v.dims.is_empty() && !several {
        let count = v.dims.len().to_string();
        fold_group(ui, "modeldims", tr("Dimensions"), &count, false, false, |ui| dimensions(ui, v, &mut ask));
    }
    if v.region.is_some() && !several {
        let (fw, fh) = model_views::view_full_size(prj, e, &shown).unwrap_or((1000.0, 1000.0));
        fold_group(ui, "modelcrop", tr("Crop"), &v.detail.clone(), false, false, |ui| crop(ui, fw, fh, v));
    }
    if !several && page.takes_from_model(&views[i]) && default_button(ui, tr("The name, gaps, tag settings and places of the overall dimensions this view sets become those of all views of the page")) {
        ask = Some(Ask::Default);
    }
    ask
}

fn view_rows(ui: &mut egui::Ui, prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, several: bool) {
    let all = &prj.layout.enclosures;
    rows(ui, "modelviewrows", |ui| {
        let now = model_views::view_enclosure(prj, kind, &views[i]);
        if !several && (all.len() > 1 || now.is_none()) {
            ui.label(tr("Enclosure"));
            let mut chosen = now.map(|e| e.id);
            egui::ComboBox::from_id_salt("modelenclosure").width(BOX).truncate().selected_text(now.map_or(tr("Enclosure not found"), |e| e.name.as_str())).show_ui(ui, |ui| {
                for e in all {
                    ui.selectable_value(&mut chosen, Some(e.id), e.name.as_str());
                }
            });
            if let Some(e) = all.iter().find(|e| Some(e.id) == chosen && now.is_none_or(|n| n.id != e.id)) {
                ViewPlace::show_enclosure(views, i, Some(e.id).filter(|id| Some(*id) != kind.enclosure()));
            }
            ui.end_row();
        }
        let Some(e) = model_views::view_enclosure(prj, kind, &views[i]) else { return };
        if !several {
            ui.label(tr("View"));
            let mut chosen = (views[i].dir, views[i].doors);
            let current = dir_label(chosen.0, chosen.1);
            egui::ComboBox::from_id_salt("modeldir").width(BOX).truncate().selected_text(&current).show_ui(ui, |ui| {
                for (d, doors, text) in view_choices() {
                    ui.selectable_value(&mut chosen, (d, doors), text);
                }
            });
            if chosen != (views[i].dir, views[i].doors) {
                let enclosure = views[i].enclosure;
                if chosen.0 != views[i].dir {
                    views[i].show(enclosure, chosen.0);
                }
                views[i].doors = chosen.1;
            }
            ui.end_row();
        }
        ui.label(tr("Scale"));
        scale(ui, prj, kind, page, views, i);
        ui.end_row();
        if !several {
            ui.label(tr("Position"));
            ui.horizontal(|ui| place(ui, page, views, i, ["x ", "y "]));
            ui.end_row();
        }
        let v = &mut views[i];
        ui.label(tr("Section"));
        ui.horizontal(|ui| {
            let mut on = v.section.is_some();
            if ui.checkbox(&mut on, "").on_hover_text(tr("Cuts the model open at a plane: what lies beyond it is left out")).changed() {
                v.section = on.then(|| SectionPlane::through_middle(Axis3::X, e));
            }
            if let Some(s) = &mut v.section {
                egui::ComboBox::from_id_salt("modelsecaxis").width(36.0).selected_text(s.axis.key()).show_ui(ui, |ui| {
                    for x in Axis3::ALL {
                        ui.selectable_value(&mut s.axis, x, x.key());
                    }
                });
                ui.add(egui::DragValue::new(&mut s.at).speed(1.0).suffix(" mm").update_while_editing(false));
                ui.checkbox(&mut s.flip, tr("Other side"));
            }
        });
        ui.end_row();
        ui.label(tr("Exploded view"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut v.explode).range(0.0..=10.0).clamp_existing_to_range(false).speed(0.01).update_while_editing(false))
                .on_hover_text(tr("How far the parts move apart (0: not exploded)"));
            egui::ComboBox::from_id_salt("modelexpaxis").width(36.0).selected_text(v.explode_axis.key()).show_ui(ui, |ui| {
                for x in Axis3::ALL {
                    ui.selectable_value(&mut v.explode_axis, x, x.key());
                }
            });
        });
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        let mut independent = views[i].independent;
        if ui.checkbox(&mut independent, tr("Independent")).on_hover_text(tr("The views of an enclosure are dragged together and have one scale and enclosure; this one stands for itself")).changed() {
            model_views::set_independent(prj, kind, page, views, i, independent);
        }
        if views[i].dir != ViewDir::DoorInside {
            ui.checkbox(&mut views[i].doors, tr("Doors closed")).on_hover_text(tr("The doors shown closed (otherwise they are left out and the inside shows)"));
        }
        ui.checkbox(&mut views[i].lineup, tr("Whole line-up")).on_hover_text(tr("The enclosures bayed with this one beside it, as they stand in the line-up"));
    });
}

fn visibility(ui: &mut egui::Ui, v: &mut ViewPlace, above: &FaceView) {
    let hidden = |ui: &mut egui::Ui, hidden: &mut bool, text: &str, tip: &str| {
        let mut shown = !*hidden;
        let r = ui.checkbox(&mut shown, text);
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
        *hidden = !shown;
    };
    egui::Grid::new("modelvisible").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
        hidden(ui, &mut v.hide_devices, tr("Devices"), "");
        hidden(ui, &mut v.hide_tags, tr("Tags"), "");
        ui.end_row();
        hidden(ui, &mut v.hide_profiles, tr("Rails and ducts"), "");
        ui.add_enabled_ui(!v.hide_tags && !v.hide_devices, |ui| {
            hidden(ui, &mut v.own_tags, tr("Legend"), tr("Devices too small for their tag show a number, listed in a legend at the right; off: they show the tag itself, made to fit"));
        });
        ui.end_row();
        let none = v.overall_width.side.or(above.overall_width.side) == Some(DimSide::None) && v.overall_height.side.or(above.overall_height.side) == Some(DimSide::None);
        let mut shown = v.overall && !none;
        ui.add_enabled_ui(v.dir != ViewDir::Iso, |ui| {
            if ui.checkbox(&mut shown, tr("Overall dimensions")).on_hover_text(tr("The overall width and height dimensioned (the depth in a top view; not in an isometric view)")).changed() {
                v.overall = shown;
                if none {
                    (v.overall_width.side, v.overall_height.side) = (Some(DimSide::Near), Some(DimSide::Near));
                }
            }
        });
        if v.dir != ViewDir::DoorInside {
            ui.add_enabled_ui(!v.hide_devices, |ui| {
                hidden(ui, &mut v.hide_plates, tr("Legend plates"), tr("The labels under the devices with their property Legend plate text"));
            });
        }
        ui.end_row();
    });
}

fn crop(ui: &mut egui::Ui, fw: f32, fh: f32, v: &mut ViewPlace) {
    let Some([x, y, w, h]) = &mut v.region else { return };
    rows(ui, "modelcroprows", |ui| {
        ui.label(tr("Position")).on_hover_text(tr("Measured in real mm from the top left corner of the view"));
        ui.horizontal(|ui| {
            ui.add(mm(x, "x ").range(0.0..=(fw - 1.0).max(0.0)));
            ui.add(mm(y, "y ").range(0.0..=(fh - 1.0).max(0.0)));
        });
        ui.end_row();
        ui.label(tr("Size"));
        ui.horizontal(|ui| {
            ui.add(mm(w, "").range(1.0..=fw.max(1.0))).on_hover_text(tr("Width"));
            ui.add(mm(h, "").range(1.0..=fh.max(1.0))).on_hover_text(tr("Height"));
        });
        ui.end_row();
        ui.label(tr("Detail letter"));
        ui.add(egui::TextEdit::singleline(&mut v.detail).id_salt("modeldetail").desired_width(40.0)).on_hover_text(tr("Frames the region with this letter in the other views of the same direction; empty: no frame"));
        ui.end_row();
    });
    if ui.button(tr("Remove crop")).on_hover_text(tr("The view shows the whole model again")).clicked() {
        v.region = None;
        v.detail.clear();
    }
}

fn dimensions(ui: &mut egui::Ui, v: &mut ViewPlace, ask: &mut Option<Ask>) {
    let mut gone = None;
    for (n, dim) in v.dims.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.selectable_label(false, format!("{:.1} mm", face_dims::length(dim))).on_hover_text(tr("Shows the settings of the dimension")).clicked() {
                *ask = Some(Ask::Dimension(DimRef::Own(n)));
            }
            if openecraft_ui::icons::button(ui, openecraft_ui::icons::Icon::Delete, tr("Delete dimension")).clicked() {
                gone = Some(n);
            }
        });
    }
    if let Some(n) = gone {
        v.remove_dim(DimRef::Own(n));
    }
}

/// The settings of a dimension of a model view; what the user asks for beside them.
pub fn dimension_card(ui: &mut egui::Ui, page: &MountingDefaults, v: &mut ViewPlace, which: DimRef, count: usize) -> Option<Ask> {
    dimension_card_for(ui, page, &mut v.overall_width, &mut v.overall_height, &mut v.dims, which, count)
}

/// Gives the other views selected what changed in view `n` since `before`; without one all its settings.
pub fn give_to_views(prj: &Project, pg: &Page, views: &mut [ViewPlace], n: usize, others: &[(usize, Option<DimRef>)], before: Option<&ViewPlace>) {
    let (kind, page, of) = (pg.kind, &pg.model.defaults, views[n].clone());
    for (i, _) in others.iter().copied() {
        views[i].take_settings(&of, before);
        if before.is_none_or(|b| b.gaps != of.gaps) && ViewPlace::group(views, i).len() > 1 && views[i].gaps != of.gaps {
            model_views::set_gaps(prj, kind, page, views, i, of.gaps);
        }
        let Some(before) = before else { continue };
        if before.scale != of.scale && views[i].scale != of.scale {
            model_views::scale_to(prj, kind, page, views, i, of.scale_value());
        }
        if before.independent != of.independent && views[i].independent != of.independent {
            model_views::set_independent(prj, kind, page, views, i, of.independent);
        }
    }
}

/// Gives the other dimensions selected what changed in dimension `dim` of view `n` since `before`; without one its style.
pub fn give_to_dimensions(views: &mut [ViewPlace], (n, dim): (usize, DimRef), others: &[(usize, Option<DimRef>)], before: Option<&ViewPlace>) {
    let mut of = views[n].clone();
    let mut before = before.cloned();
    for (i, other) in others.iter().filter_map(|(i, other)| Some((*i, (*other)?))) {
        views[i].take_dim_settings(other, &mut of, dim, before.as_mut());
    }
}

/// The directions a 3D model view can be added from, the enclosure of the page first.
/// Returns `(enclosure_id, dir, doors_closed)`.
pub fn add_view_menu(ui: &mut egui::Ui, prj: &Project, kind: PageKind) -> Option<(u64, ViewDir, bool)> {
    let mut all: Vec<_> = prj.layout.enclosures.iter().collect();
    all.sort_by_key(|e| Some(e.id) != kind.enclosure());
    let several = all.len() > 1;
    let mut add = None;
    let choices = view_choices();
    for e in all {
        let mut entries = |ui: &mut egui::Ui| {
            for (dir, doors, label) in choices {
                if ui.button(label).clicked() {
                    add = Some((e.id, dir, doors));
                    ui.close();
                }
            }
        };
        if several {
            ui.menu_button(e.name.as_str(), entries);
        } else {
            entries(ui);
        }
    }
    add
}

/// The views of a 3D model view page with their place and scale; the view clicked.
pub fn view_list(ui: &mut egui::Ui, prj: &Project, pg: &Page, views: &mut [ViewPlace]) -> Option<usize> {
    let (kind, page) = (pg.kind, &pg.model.defaults);
    let mut clicked = None;
    let cols = [
        Column::new("view", tr("View")),
        Column::new("x", "x"),
        Column::new("y", "y"),
        Column::new("scale", tr("Scale")),
    ];
    let mut table = Table::new(ui, "modelviews", &cols).max_height(240.0);
    let names: Vec<String> = (0..views.len())
        .map(|i| {
            let e = model_views::view_enclosure(prj, kind, &views[i]);
            let dir = dir_label(views[i].dir, views[i].doors);
            let mut name = e.map_or_else(|| tr("Enclosure not found").to_string(), |e| format!("{} {dir}", e.name));
            if !views[i].detail.is_empty() {
                name = format!("{} - {name}", views[i].detail);
            }
            name
        })
        .collect();
    let xs: Vec<String> = views.iter().map(|v| format!("{:.1}", v.at_value()[0])).collect();
    let ys: Vec<String> = views.iter().map(|v| format!("{:.1}", v.at_value()[1])).collect();
    let scales: Vec<String> = views.iter().map(|v| format!("{:.1}", v.scale_value())).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => names.iter().take(500).map(String::as_str).collect(),
                1 => xs.iter().take(500).map(String::as_str).collect(),
                2 => ys.iter().take(500).map(String::as_str).collect(),
                _ => scales.iter().take(500).map(String::as_str).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, names.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, xs.iter().map(String::as_str)),
            2 => table.fit_content(ui, col, ys.iter().map(String::as_str)),
            _ => table.fit_content(ui, col, scales.iter().map(String::as_str)),
        }
    }
    let mut order: Vec<usize> = (0..views.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => names[i].as_str(),
                1 => xs[i].as_str(),
                2 => ys[i].as_str(),
                _ => scales[i].as_str(),
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        row.col(|ui| {
            if ui.selectable_label(false, &names[i]).on_hover_text(&names[i]).clicked() {
                clicked = Some(i);
            }
        });
        let mut at = views[i].at_value();
        let mut moved = false;
        row.col(|ui| {
            ui.push_id(i, |ui| {
                moved |= ui.add(mm(&mut at[0], "")).changed();
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                moved |= ui.add(mm(&mut at[1], "")).changed();
            });
        });
        if moved {
            ViewPlace::move_alone(page, views, i, at);
        }
        row.col(|ui| {
            ui.push_id(i, |ui| {
                scale(ui, prj, kind, page, views, i);
            });
        });
    });
    clicked
}

/// [`page_options`] on the page `pg` itself, whose views follow its gaps.
pub fn page_settings(ui: &mut egui::Ui, prj: &Project, pg: &mut Page, application: &MountingDefaults) {
    let before = PageShows::of_model(pg);
    let mut shows = before.clone();
    page_options(ui, &mut shows, application);
    if shows.defaults.gaps != before.defaults.gaps && !pg.model.placed.is_empty() {
        model_views::arrange_all(prj, pg.kind, &shows.defaults, &mut pg.model.placed);
    }
    (pg.hide_enclosure_info, pg.hide_scale, pg.tag_legend_at) = (shows.hide_enclosure_info, shows.hide_scale, shows.legend_at);
    pg.model.defaults = shows.defaults;
}

/// What the model view page writes, where its legend stands and what its views take from it.
pub fn page_options(ui: &mut egui::Ui, shows: &mut PageShows, application: &MountingDefaults) {
    page_options_for(ui, shows, application, true);
}
