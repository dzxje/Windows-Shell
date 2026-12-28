//! Draws a page into a file without a window: `tasks --render processes out.png light en scale=2`.
use crate::demo;
use crate::state::{Ask, Page};
use crate::ui::Ui;
use crate::views::frame;
use tasks_core::text::Lang;
use window::render::Shot;
use windows::core::{Error, Result};
use windows::Win32::Foundation::E_INVALIDARG;

/// `page out.png [light] [vi|en] [scale=2] [size=980x680]`; the page can also be `question`.
pub fn run(args: &[String]) -> Result<()> {
    let wrong = || Error::new(E_INVALIDARG, "--render processes|performance|startup|question out.png [light] [vi|en] [scale=2] [size=980x680]");
    let (Some(name), Some(file)) = (args.first(), args.get(1)) else { return Err(wrong()) };
    let shot = Shot::parse(&args[2..]);
    let page = page(if name == "question" { "processes" } else { name }).ok_or_else(wrong)?;
    let mut st = demo::state(!shot.light, if shot.english { Lang::En } else { Lang::Vi }, page);
    if name == "question" {
        st.ask = st.rows.iter().find(|r| r.critical && !r.title.is_empty()).map(|r| Ask { title: r.title.clone(), ids: r.ids.clone(), critical: true, system: true });
    }
    shot.save(file, |p| frame::draw(&mut Ui::new(p, &st)))
}

pub fn page(name: &str) -> Option<Page> {
    Some(match name {
        "processes" => Page::Processes,
        "performance" => Page::Performance,
        "startup" => Page::Startup,
        _ => return None,
    })
}
