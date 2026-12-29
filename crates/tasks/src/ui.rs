//! The shared controls, seen with the state of this program.
use crate::state::{Act, State};
use window::look::Look;
pub use window::ui::{Model, Role, RADIUS, SMALL, SWITCH_W};

pub type Ui<'a, 'b> = window::ui::Ui<'a, 'b, State>;
pub type Spot = window::ui::Spot<Act>;

impl Model for State {
    type Act = Act;
    fn vi(&self) -> bool {
        self.lang == tasks_core::text::Lang::Vi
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
