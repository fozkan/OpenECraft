use super::*;
pub(crate) use openecraft_panes::app::help_pane::*;
use openecraft_panes::app::help_pane::Section;

impl App {
    /// Shows the version (Help › About).
    pub(super) fn help_about(&mut self) {
        self.help.open(Section::About);
        self.show_pane(Pane::Tool(ToolPane::Help));
    }

    /// Shows the legal notice, the disclaimer and the privacy notice (Help › Legal and privacy).
    pub(super) fn help_legal(&mut self) {
        self.help.open(Section::Legal);
        self.show_pane(Pane::Tool(ToolPane::Help));
    }

    /// Shows a version of the history (`None`: the overview of all; Help › Version history).
    pub(super) fn help_version(&mut self, version: Option<usize>) {
        self.help.open(version.map_or(Section::Versions, Section::Version));
        self.show_pane(Pane::Tool(ToolPane::Help));
    }

    /// Opens the help at the chapter of a pane.
    pub(super) fn help_for(&mut self, pane: Pane) {
        self.help_chapter(chapter_of(pane));
    }

    /// Opens a chapter of the tutorial in the Help pane.
    pub(super) fn help_chapter(&mut self, chapter: usize) {
        self.help.open(Section::Tutorial(chapter));
        self.show_pane(Pane::Tool(ToolPane::Help));
    }
}

#[cfg(test)]
mod tests;
