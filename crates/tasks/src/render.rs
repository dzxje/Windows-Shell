//! Draws a page into a file without a window: `tasks --render processes out.png light en scale=2`.
use crate::demo;
use crate::state::Page;
use crate::ui::Ui;
use crate::views::frame;
use tasks_core::text::Lang;
use window::render::Shot;
use windows::core::{Error, Result};
use windows::Win32::Foundation::E_INVALIDARG;

/// `page out.png [light] [vi|en] [scale=2] [size=980x680]`; some are a page with something over it.
pub fn run(args: &[String]) -> Result<()> {
    let wrong =
        || Error::new(E_INVALIDARG, "--render processes|performance|gpu|history|startup|users|details|services|menu|priority|run|question|service out.png [light] [vi|en] [scale=2] [size=980x680]");
    let (Some(name), Some(file)) = (args.first(), args.get(1)) else { return Err(wrong()) };
    let shot = Shot::parse(&args[2..]);
    let under = match name.as_str() {
        "question" | "menu" | "run" => "processes",
        "gpu" => "performance",
        "priority" => "details",
        "service" => "services",
        page => page,
    };
    let page = page(under).ok_or_else(wrong)?;
    let mut st = demo::state(!shot.light, if shot.english { Lang::En } else { Lang::Vi }, page);
    demo::over(&mut st, name);
    shot.save(file, |p| frame::draw(&mut Ui::new(p, &st)))
}

pub fn page(name: &str) -> Option<Page> {
    Some(match name {
        "processes" => Page::Processes,
        "performance" => Page::Performance,
        "history" => Page::Past,
        "startup" => Page::Startup,
        "users" => Page::Users,
        "details" => Page::Details,
        "services" => Page::Services,
        _ => return None,
    })
}
