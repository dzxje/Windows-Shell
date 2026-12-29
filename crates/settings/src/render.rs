//! Draws a page into a file without a window, with an invented computer: `settings --render look out.png light en scale=2`.
use crate::state::State;
use crate::view::{self, Ui};
use files_core::text::Lang;
use settings::catalog::Page;
use settings::demo;
use window::look::Look;
use window::render::Shot;
use windows::core::{Error, Result};
use windows::Win32::Foundation::E_INVALIDARG;

pub fn run(args: &[String]) -> Result<()> {
    let wrong = || Error::new(E_INVALIDARG, "--render overview|taskbar|files|look|sound|system|about|question|search out.png [light] [vi|en] [scale=2] [size=980x680]");
    let (Some(name), Some(file)) = (args.first(), args.get(1)) else { return Err(wrong()) };
    let shot = Shot::parse(&args[2..]);
    let page = match name.as_str() {
        "question" => Page::Files,
        "search" => Page::Overview,
        other => Page::from_id(other).ok_or_else(wrong)?,
    };
    let mut st = State { page, lang: if shot.english { Lang::En } else { Lang::Vi }, look: Look::plain(!shot.light), facts: demo::facts(), ..Default::default() };
    st.ask = name == "question";
    if name == "search" {
        st.query = if shot.english { "screen" } else { "man hinh" }.into();
        st.typing = true;
    }
    let blocks = st.blocks();
    shot.save(file, |p| {
        view::draw(&mut Ui::new(p, &st), &blocks);
    })
}
