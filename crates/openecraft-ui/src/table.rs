//! Resizable, persistent tables with a fixed header and virtualized rows.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::hash::Hash;
use egui::{emath::GuiRounding as _, Id, RichText, Sense, Ui};
use egui_extras::{Column as Width, TableBuilder};
pub use egui_extras::TableRow;
use openecraft_i18n::tr;
use serde::{Deserialize, Serialize};
use crate::icons::{self, Icon};

const MIN_WIDTH: f32 = 48.0;
/// The height of a control in the compact density, which the widths of [`Column::fixed`] and [`Column::min`] are given for.
const COMPACT: f32 = 20.0;

#[derive(Clone)]
pub struct Column {
    key: String,
    title: String,
    fixed: Option<f32>,
    min: f32,
}

impl Column {
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self { key: key.into(), title: title.into(), fixed: None, min: MIN_WIDTH }
    }

    pub fn fixed(mut self, width: f32) -> Self {
        self.fixed = Some(width);
        self
    }

    /// The least width the column starts with and is fitted to: what its controls need. The user may drag it narrower.
    pub fn min(mut self, width: f32) -> Self {
        self.min = width;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sort {
    pub column: usize,
    pub descending: bool,
}

impl Sort {
    pub fn compare(self, left: &str, right: &str) -> Ordering {
        let number = |text: &str| text.trim().parse::<f64>().ok().filter(|value| value.is_finite());
        let order = match (number(left), number(right)) {
            (Some(left), Some(right)) => left.total_cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => openecraft_parts::natural_cmp(left, right),
        };
        if self.descending { order.reverse() } else { order }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FitAll {
    Width,
    Contents,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    widths: Vec<f32>,
    sort: Option<Sort>,
    #[serde(default)]
    wrap: bool,
    #[serde(skip)]
    auto_size: Option<usize>,
    #[serde(skip)]
    rendered: Vec<f32>,
    #[serde(skip)]
    target: Option<f32>,
    #[serde(skip)]
    drag: Option<(usize, f32, f32)>,
    #[serde(skip)]
    fit_all: Option<FitAll>,
}

/// Height needed to render `text` wrapped into `wrap_width` pixels with `font`.
pub fn wrapped_cell_height(ui: &Ui, text: &str, font: &egui::FontId, wrap_width: f32) -> f32 {
    let wrap_width = wrap_width.max(16.0);
    if !text.contains('\n') && text.len() as f32 * font.size <= wrap_width {
        return ui.text_style_height(&egui::TextStyle::Body);
    }
    ui.painter()
        .layout(text.to_string(), font.clone(), ui.visuals().text_color(), wrap_width)
        .size()
        .y
}

fn target_inner_width(ui: &Ui, viewport_width: f32, columns: &[Column]) -> f32 {
    let table_style = ui.visuals().table;
    let sep = table_style.column_stroke.width;
    let overhead = table_style.outer_stroke.width * 2.0
        + ui.spacing().scroll.allocated_width()
        + table_style.cell_margin.sum().x * columns.len() as f32
        + sep * columns.len().saturating_sub(1) as f32;
    (viewport_width - overhead - 0.1).max(0.0)
}

fn measure_column_width<'text>(ui: &Ui, title: &str, texts: impl IntoIterator<Item = &'text str>) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let measure = |text: &str| ui.painter().layout_no_wrap(text.replace('\n', " "), font.clone(), ui.visuals().text_color()).size().x;
    (texts.into_iter().map(measure).fold(measure(title) + 20.0, f32::max).max(MIN_WIDTH) + 12.0).ceil()
}

fn round_widths_to_budget(out: &mut [f32], resizable: &[usize], budget: f32) {
    let Some((&last, rest)) = resizable.split_last() else { return };
    let mut used = 0.0;
    for &index in rest {
        let rounded = out[index].round().max(MIN_WIDTH);
        out[index] = rounded;
        used += rounded;
    }
    out[last] = (budget.floor() - used).max(MIN_WIDTH);
}

fn fit_proportional(columns: &[Column], desired: &[f32], target_inner: f32) -> Vec<f32> {
    let fixed_sum: f32 = columns.iter().filter_map(|column| column.fixed).sum();
    let budget = (target_inner - fixed_sum).max(0.0);
    let resizable: Vec<usize> = columns.iter().enumerate().filter_map(|(index, column)| column.fixed.is_none().then_some(index)).collect();
    if resizable.is_empty() {
        return columns.iter().map(|column| column.fixed.unwrap_or(MIN_WIDTH)).collect();
    }
    let clamped: Vec<f32> = desired.iter().map(|width| width.max(MIN_WIDTH)).collect();
    let total: f32 = resizable.iter().map(|&index| clamped[index]).sum();
    let mut out: Vec<f32> = columns.iter().enumerate().map(|(index, column)| column.fixed.unwrap_or(clamped[index])).collect();
    if total > 0.0 && budget > resizable.len() as f32 * MIN_WIDTH {
        if total <= budget {
            let scale = budget / total;
            for &index in &resizable {
                out[index] *= scale;
            }
        } else {
            let spare_budget = budget - resizable.len() as f32 * MIN_WIDTH;
            let excess_total: f32 = resizable.iter().map(|&index| (clamped[index] - MIN_WIDTH).max(0.0)).sum();
            if excess_total > 0.0 {
                let scale = (spare_budget / excess_total).min(1.0);
                for &index in &resizable {
                    out[index] = MIN_WIDTH + (clamped[index] - MIN_WIDTH).max(0.0) * scale;
                }
            }
        }
        round_widths_to_budget(&mut out, &resizable, budget);
    } else if total > budget {
        for &index in &resizable {
            out[index] = MIN_WIDTH;
        }
    }
    out
}

fn fit_to_width(columns: &[Column], target_inner: f32) -> Vec<f32> {
    let fixed_sum: f32 = columns.iter().filter_map(|column| column.fixed).sum();
    let resizable: Vec<usize> = columns.iter().enumerate().filter_map(|(index, column)| column.fixed.is_none().then_some(index)).collect();
    let budget = (target_inner - fixed_sum).max(0.0);
    let share = if !resizable.is_empty() {
        (budget / resizable.len() as f32).max(MIN_WIDTH)
    } else {
        MIN_WIDTH
    };
    let mut out: Vec<f32> = columns.iter().map(|column| column.fixed.unwrap_or(share)).collect();
    if !resizable.is_empty() && budget > resizable.len() as f32 * MIN_WIDTH {
        round_widths_to_budget(&mut out, &resizable, budget);
    }
    for &index in &resizable {
        out[index] = out[index].max(columns[index].min);
    }
    out
}

fn effective_widths(columns: &[Column], base: &[f32], target_inner: f32) -> Vec<f32> {
    if base.len() != columns.len() {
        return fit_to_width(columns, target_inner);
    }
    let mut fixed_sum = 0.0;
    let mut resizable_sum = 0.0;
    let mut resizable = Vec::new();
    let mut widths: Vec<f32> = columns
        .iter()
        .enumerate()
        .zip(base)
        .map(|((index, column), &width)| {
            if let Some(fixed) = column.fixed {
                fixed_sum += fixed;
                fixed
            } else {
                let width = width.max(MIN_WIDTH).round();
                resizable_sum += width;
                resizable.push(index);
                width
            }
        })
        .collect();
    let target_resizable = (target_inner - fixed_sum).max(0.0);
    if resizable_sum > 0.0 && target_resizable > resizable_sum {
        let scale = target_resizable / resizable_sum;
        for &index in &resizable {
            widths[index] *= scale;
        }
        round_widths_to_budget(&mut widths, &resizable, target_resizable);
    }
    widths
}

fn apply_drag(state: &mut State, columns: &[Column], effective: &mut [f32], pointer_x: Option<f32>, pointer_down: bool) {
    let Some((index, start_width, start_x)) = state.drag else { return };
    if !pointer_down || columns.get(index).is_none_or(|column| column.fixed.is_some()) {
        state.drag = None;
        return;
    }
    if let Some(pointer_x) = pointer_x {
        let new_width = (start_width + (pointer_x - start_x)).max(MIN_WIDTH).round();
        if let Some(width) = effective.get_mut(index) {
            *width = new_width;
        }
        state.widths = effective.to_vec();
    }
}

fn show_menu(ui: &mut Ui, state: &mut State, fit_column: Option<usize>, wraps: bool) {
    if let Some(index) = fit_column {
        if icons::text_button(ui, Icon::FitContents, tr("Fit this column")).clicked() {
            state.auto_size = Some(index);
            ui.ctx().request_repaint();
            ui.close();
        }
        ui.separator();
    }
    if icons::text_button(ui, Icon::FitWidth, tr("Fit width")).clicked() {
        state.auto_size = None;
        state.drag = None;
        state.fit_all = Some(FitAll::Width);
        ui.ctx().request_repaint();
        ui.close();
    }
    if icons::text_button(ui, Icon::FitContents, tr("Fit contents")).clicked() {
        state.auto_size = None;
        state.drag = None;
        state.fit_all = Some(FitAll::Contents);
        ui.ctx().request_repaint();
        ui.close();
    }
    if wraps && ui.checkbox(&mut state.wrap, tr("Wrap text")).changed() {
        ui.ctx().request_repaint();
        ui.close();
    }
    if state.sort.is_some() && icons::text_button(ui, Icon::ClearSort, tr("Reset sort")).clicked() {
        state.sort = None;
        ui.ctx().request_repaint();
        ui.close();
    }
}

pub struct Table<'a> {
    id: Id,
    columns: Cow<'a, [Column]>,
    state: State,
    max_height: Option<f32>,
    /// Whether the rows grow with a wrapped text ([`Table::show_wrapped`]).
    wraps: bool,
}

impl<'a> Table<'a> {
    pub fn new(ui: &Ui, key: impl Hash + std::fmt::Debug, columns: &'a [Column]) -> Self {
        let id = Id::unique(("openecraft_table", key, columns.iter().map(|column| &column.key).collect::<Vec<_>>()));
        let mut state = ui.data_mut(|data| data.get_persisted::<State>(id)).unwrap_or_default();
        if state.widths.len() != columns.len() || state.widths.iter().any(|width| !width.is_finite() || *width < 0.0) {
            state.widths.clear();
            state.rendered.clear();
            state.target = None;
            state.drag = None;
            state.fit_all = None;
        }
        // Larger controls need more room than the compact ones the widths are given for.
        let scale = ui.spacing().interact_size.y / COMPACT;
        let columns = if scale > 1.0 {
            Cow::Owned(columns.iter().cloned().map(|column| Column { fixed: column.fixed.map(|width| width * scale), min: column.min * scale, ..column }).collect())
        } else {
            Cow::Borrowed(columns)
        };
        state.sort = state.sort.filter(|sort| columns.get(sort.column).is_some_and(|column| column.fixed.is_none()));
        Self { id, columns, state, max_height: None, wraps: true }
    }

    /// Cap the vertical scroll area height for embedded tables.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    pub fn sort(&self) -> Option<Sort> {
        self.state.sort
    }

    /// Keeps the rows where they are while a cell is edited, a value dragged or a menu open, so that the field or the menu
    /// does not change to another row when the value sorted by changes. `order`: the rows as they are sorted now.
    pub fn hold_order(&self, ui: &Ui, order: &mut Vec<usize>) {
        let area = ui.available_rect_before_wrap();
        let used = [ui.memory(|memory| memory.focused()), ui.ctx().dragged_id()];
        let busy = egui::Popup::is_any_open(ui.ctx())
            || used.into_iter().flatten().any(|id| ui.ctx().read_response(id).is_some_and(|response| response.rect.intersects(area)));
        let id = self.id.with("order");
        let same_rows = |held: &[usize]| {
            let (mut held, mut now) = (held.to_vec(), order.to_vec());
            held.sort_unstable();
            now.sort_unstable();
            held == now
        };
        let held = if busy { ui.data(|data| data.get_temp::<(Option<Sort>, Vec<usize>)>(id)) } else { None };
        let held = held.filter(|(sort, rows)| *sort == self.state.sort && same_rows(rows));
        match held {
            Some((_, rows)) => *order = rows,
            None => {
                let now = (self.state.sort, order.clone());
                ui.data_mut(|data| data.insert_temp(id, now));
            }
        }
    }

    pub fn wrap(&self) -> bool {
        self.state.wrap
    }

    /// A double-click requests measurement of the whole column, including off-screen rows.
    pub fn auto_size_column(&self) -> Option<usize> {
        self.state.auto_size
    }

    pub fn fit_all_requested(&self) -> bool {
        self.state.fit_all.is_some()
    }

    pub fn fit_content<'text>(&mut self, ui: &Ui, column: usize, texts: impl IntoIterator<Item = &'text str>) {
        self.state.auto_size = None;
        let Some(width) = self.state.widths.get_mut(column) else { return };
        *width = measure_column_width(ui, &self.columns[column].title, texts).max(self.columns[column].min);
        self.state.rendered = self.state.widths.clone();
    }

    pub fn fit_all_content<'text, I>(&mut self, ui: &Ui, mut column_texts: impl FnMut(usize) -> I)
    where
        I: IntoIterator<Item = &'text str>,
    {
        let mode = self.state.fit_all.take();
        self.state.drag = None;
        let measured: Vec<f32> = self
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| column.fixed.unwrap_or_else(|| measure_column_width(ui, &column.title, column_texts(index)).max(column.min)))
            .collect();
        self.state.widths = match mode {
            Some(FitAll::Contents) => measured,
            _ => {
                let budget = self.state.target.unwrap_or_else(|| target_inner_width(ui, ui.available_width(), &self.columns));
                fit_proportional(&self.columns, &measured, budget)
            }
        };
        for (width, column) in self.state.widths.iter_mut().zip(self.columns.iter()) {
            if column.fixed.is_none() {
                *width = width.max(column.min);
            }
        }
        self.state.rendered = self.state.widths.clone();
        self.state.target = Some(self.state.target.unwrap_or_else(|| target_inner_width(ui, ui.available_width(), &self.columns)));
    }

    /// `row_ui` is for row-wide interactions; put cell widgets inside `row.col`.
    pub fn show(mut self, ui: &mut Ui, row_count: usize, header_extra: impl FnMut(&mut Ui, usize), draw_row: impl FnMut(&mut Ui, TableRow<'_, '_>)) {
        self.wraps = false;
        self.show_wrapped(ui, row_count, |_, _, _| Vec::new(), header_extra, draw_row);
    }

    /// Like [`Self::show`], using `row_heights(ui, column_widths, base_height)` when text wrapping is enabled.
    pub fn show_wrapped(
        mut self,
        ui: &mut Ui,
        row_count: usize,
        row_heights: impl FnOnce(&Ui, &[f32], f32) -> Vec<f32>,
        mut header_extra: impl FnMut(&mut Ui, usize),
        mut draw_row: impl FnMut(&mut Ui, TableRow<'_, '_>),
    ) {
        if self.columns.is_empty() {
            return;
        }
        let height = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body));
        let viewport_width = ui.available_width();
        let header_left = ui.cursor().left();
        let header_top = ui.cursor().top();
        let header_right = header_left + viewport_width;
        let header_outer_h = height + ui.visuals().table.cell_margin.sum().y + ui.visuals().table.outer_stroke.width;
        let mut hscroll = egui::ScrollArea::horizontal().id_salt(self.id.with("horizontal")).auto_shrink([false, self.max_height.is_some()]);
        if let Some(max_h) = self.max_height {
            hscroll = hscroll.max_height(max_h);
        }
        hscroll.show(ui, |ui| {
            ui.set_width(viewport_width);
            if !(self.wraps && self.state.wrap) {
                // A row is one line high: what does not fit ends with "…", links and buttons too.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            }
            let target_inner = target_inner_width(ui, viewport_width, &self.columns);
            let (pointer_x, pointer_down) = ui.input(|input| (input.pointer.latest_pos().map(|pos| pos.x), input.pointer.any_down()));
            let viewport_changed = self.state.target.is_none_or(|prev| (prev - target_inner).abs() > 0.5);
            // Only rescale proportionally when the pane width actually changed; during/after
            // manual column resizing keep all other columns frozen at their current widths.
            let mut effective = if (self.state.drag.is_some() || !viewport_changed) && self.state.rendered.len() == self.columns.len() {
                self.state.rendered.clone()
            } else {
                effective_widths(&self.columns, &self.state.widths, target_inner)
            };
            // The widths shown last may be those of another density.
            for (width, column) in effective.iter_mut().zip(self.columns.iter()) {
                if let Some(fixed) = column.fixed {
                    *width = fixed;
                }
            }
            if self.state.widths.len() != self.columns.len() {
                self.state.widths = effective.clone();
            }
            let table_left = ui.cursor().left();
            let table_top = ui.cursor().top();
            let local_pointer_x = pointer_x.map(|px| px - table_left);
            // Apply active column drag before TableBuilder draws so header, cells,
            // vertical borders and the resize guide all move on the same frame.
            apply_drag(&mut self.state, &self.columns, &mut effective, local_pointer_x, pointer_down);
            self.state.rendered = effective.clone();
            self.state.target = Some(target_inner);
            let mut builder = TableBuilder::new(ui).id_salt(self.id).striped(true).resizable(false);
            if let Some(max_h) = self.max_height {
                builder = builder.max_scroll_height(max_h).min_scrolled_height(0.0).auto_shrink([false, true]);
            }
            for &width in &effective {
                builder = builder.column(Width::exact(width).clip(true).resizable(false));
            }
            builder.reset();
            builder.header(height, |mut row| {
                for (index, column) in self.columns.iter().enumerate() {
                    let mut header_rect = egui::Rect::NOTHING;
                    row.col(|ui| {
                        header_rect = ui.max_rect();
                        let response = ui.interact(header_rect, ui.scope_id().with("header"), Sense::click());
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(&column.title).strong()).truncate().selectable(false));
                            if let Some(sort) = self.state.sort.filter(|sort| sort.column == index) {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                                icons::paint(ui.painter(), rect, if sort.descending { Icon::ChevronDown } else { Icon::ChevronUp }, ui.visuals().text_color());
                            }
                            header_extra(ui, index);
                        });
                        if column.fixed.is_none() {
                            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &column.title));
                            if response.double_clicked() {
                                self.state.auto_size = Some(index);
                            } else if response.clicked() {
                                self.state.sort = match self.state.sort {
                                    Some(sort) if sort.column == index && !sort.descending => Some(Sort { column: index, descending: true }),
                                    Some(sort) if sort.column == index => None,
                                    _ => Some(Sort { column: index, descending: false }),
                                };
                            }
                            if response.clicked() {
                                ui.ctx().request_repaint();
                            }
                            response.clone().on_hover_text(tr("Click to sort. Double-click to fit contents."));
                        }
                        if row_count > 0 {
                            response.context_menu(|ui| show_menu(ui, &mut self.state, column.fixed.is_none().then_some(index), self.wraps));
                        }
                    });
                    if column.fixed.is_none() && row.response().ctx.input(|input| {
                        input.pointer.button_double_clicked(egui::PointerButton::Primary) && input.pointer.interact_pos().is_some_and(|position| {
                            (position.x - header_rect.right()).abs() < 10.0 && position.y >= header_rect.top() && position.y <= header_rect.bottom()
                        })
                    }) {
                        self.state.auto_size = Some(index);
                        row.response().ctx.request_repaint();
                    }
                }
            }).body(|mut body| {
                let heights = if self.wraps && self.state.wrap { row_heights(body.ui_mut(), &effective, height) } else { Vec::new() };
                let mut row_ui = body.ui_mut().new_child(egui::UiBuilder::new().id_salt("row_interactions"));
                if self.wraps && self.state.wrap && heights.len() == row_count {
                    body.heterogeneous_rows(heights.into_iter(), |row| draw_row(&mut row_ui, row));
                } else {
                    body.rows(height, row_count, |row| draw_row(&mut row_ui, row));
                }
            });
            let table_bottom = ui.cursor().top();
            let table_style = ui.visuals().table;
            let sep = table_style.column_stroke.width;
            let margin_x = table_style.cell_margin.sum().x;
            let grab = ui.style().interaction.resize_grab_radius_side.max(4.0);
            let mut x = (table_left + table_style.outer_stroke.width).round_ui();
            for (index, column) in self.columns.iter().enumerate() {
                if index > 0 {
                    x += sep;
                }
                x = (x + effective[index] + margin_x).round_ui();
                if column.fixed.is_some() {
                    continue;
                }
                let line_x = x + 0.5 * sep;
                let line_rect = egui::Rect::from_x_y_ranges((line_x - grab)..=(line_x + grab), table_top..=table_bottom);
                let resize_id = self.id.with(("resize_col", index));
                let response = ui.interact(line_rect, resize_id, Sense::click_and_drag());
                if response.double_clicked() {
                    self.state.auto_size = Some(index);
                    ui.ctx().request_repaint();
                } else if self.state.drag.is_none() && response.is_pointer_button_down_on() {
                    if let Some(local_x) = local_pointer_x {
                        self.state.drag = Some((index, effective[index], local_x));
                    }
                }
                let dragging_this = self.state.drag.is_some_and(|(drag_index, _, _)| drag_index == index);
                let dragging_other = self.state.drag.is_some_and(|(drag_index, _, _)| drag_index != index);
                let hover = response.hovered() && !dragging_other;
                if hover || dragging_this {
                    ui.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                }
                let stroke = ui.resize_line_stroke(resize_id, egui::HighlightState::new(hover, dragging_this), ui.visuals().table_resize_stroke());
                if !stroke.is_empty() {
                    ui.painter().vline(line_x, table_top..=table_bottom, stroke);
                }
            }
        });
        // Single theme-native menu button overlaid in the top-right corner of the table header
        // (zero extra vertical space, stays pinned when horizontally scrolled); omitted when empty.
        if row_count > 0 {
            let btn_size = ui.spacing().interact_size.y.min(header_outer_h);
            let corner_rect = egui::Rect::from_min_size(
                egui::pos2((header_right - btn_size).max(header_left), header_top + (header_outer_h - btn_size) * 0.5),
                egui::vec2(btn_size, btn_size),
            );
            ui.painter().rect_filled(corner_rect, ui.visuals().widgets.inactive.corner_radius, ui.visuals().table.header_fill);
            let mut corner_ui = ui.new_child(egui::UiBuilder::new().id_salt(self.id.with("corner_menu")).max_rect(corner_rect).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
            // Draw without `row_menu::Offered` so table chrome never leaks into an enclosing card's row menu.
            let menu_button = icons::button(&mut corner_ui, Icon::Dots, "");
            menu_button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Table options")));
            let menu_button = menu_button.on_hover_text(tr("Table options"));
            let open = egui::Popup::menu(&menu_button).show(|ui| show_menu(ui, &mut self.state, None, self.wraps)).is_some();
            if !open && menu_button.has_focus() {
                menu_button.surrender_focus();
            }
        }
        ui.data_mut(|data| data.insert_persisted(self.id, self.state));
    }
}

#[cfg(test)]
mod tests;
