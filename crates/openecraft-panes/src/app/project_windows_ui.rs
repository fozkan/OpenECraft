//! Several projects open at once (see `crate::projects`): the first project is in the
//! main window, every other one in a window of its own that names it. `App` holds the
//! state of one project in `session` and `editor`: the one in front, whose window has
//! the focus; the others are parked here and swapped in while their panes are drawn.
//! The panes without a project of their own follow the window in front. The browser has
//! one window, so it keeps one project.

use super::*;

/// A project that is not the one in `App::session`.
pub struct Parked {
    pub project: u32,
    pub session: Session,
    pub editor: Editor,
    /// The selection and the typed reply of the Review pane belong to the project.
    pub review_ui: super::review_ui::ReviewUi,
    /// So does what the Compare pane compares it with.
    pub compare_ui: super::compare_ui::CompareUi,
    /// The translations being worked out or shown belong to the project.
    pub languages_ui: super::languages_ui::LanguagesUi,
    /// Each window lists the pages of a working section of its own.
    pub page_filter: super::page_filter_ui::PageFilter,
    /// And keeps the cells of its own page list.
    pub page_list: super::page_list_ui::PageListUi,
    /// And the pictures of its pages.
    pub page_preview: Box<super::page_preview_ui::PagePreviewUi>,
    /// So do the machine being edited and the sheets planned in the Machining pane.
    pub machining_ui: super::machining_ui::MachiningUi,
}
