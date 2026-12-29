//! What the window shows. The view reads it, only the program changes it.
use files_core::text::Lang;
use settings::catalog::Page;
use settings::facts::Facts;
use settings::page::{blocks, Act, Block};
use window::look::Look;
use window::ui::Model;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub struct State {
    pub page: Page,
    pub lang: Lang,
    pub look: Look,
    pub facts: Facts,
    pub query: String,
    /// The search field has the keyboard.
    pub typing: bool,
    pub scroll: f32,
    pub hover: Option<Act>,
    pub down: Option<Act>,
    /// Shown only when the keyboard put it there.
    pub focus: Option<Act>,
    /// The key of the setting the search went to, until something else is done.
    pub found: Option<&'static str>,
    /// Asking before folders are made to open with Tệp.
    pub ask: bool,
    /// A short message at the bottom.
    pub note: Option<String>,
    pub maximized: bool,
    /// Another window is in front.
    pub inactive: bool,
}

impl State {
    pub fn t<'a>(&self, vi: &'a str, en: &'a str) -> &'a str {
        match self.lang {
            Lang::Vi => vi,
            Lang::En => en,
        }
    }
    pub fn blocks(&self) -> Vec<Block> {
        blocks(self.page, &self.query, &self.facts, self.lang, VERSION)
    }
}

impl Model for State {
    type Act = Act;
    fn vi(&self) -> bool {
        self.lang == Lang::Vi
    }
    fn look(&self) -> &Look {
        &self.look
    }
    fn hover(&self) -> Option<&Act> {
        self.hover.as_ref()
    }
    fn down(&self) -> Option<&Act> {
        self.down.as_ref()
    }
}
