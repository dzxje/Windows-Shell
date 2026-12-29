//! Draws the window into a file without opening it: `files --render list out.png`. All that it shows is invented.
use crate::demo::{self, select};
use crate::look::Look;
use crate::os::read::ReadError;
use crate::state::{Field, Job, JobKind, Menu, Rename, State, Toast};
use crate::views::{self, Ui};
use crate::{menus, png};
use files_core::layout::{place_menu, thumb, TOP};
use files_core::path::Place;
use files_core::tabs::View;
use files_core::text::Lang;
use smooth_compose::painter::Painter;
use smooth_compose::Gfx;
use smooth_core::edit::TextBox;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::WinRT::*;

/// The room of wallpaper around the window.
const AROUND: f32 = 40.0;

pub const VIEWS: &str = "list grid menu rename deleted thispc details narrow empty error";

fn scene(view: &str, lang: Lang, look: Look) -> Option<State> {
    let size = if view == "narrow" { (726.0, 720.0) } else { (1180.0, 720.0) };
    let mut st = demo::state(lang, look, size);
    let three = ["Báo cáo quý 4.pdf", "Ảnh chụp màn hình 31-12.png", "Demo thanh tác vụ.mp4"];
    match view {
        "list" | "narrow" => {
            select(&mut st, &three);
            st.jobs.push(Job {
                id: 1,
                kind: JobKind::Copy,
                what: if lang == Lang::Vi { "128 ảnh sang D:".into() } else { "128 photos to D:".into() },
                done: 64,
                total: 100,
                paused: false,
                control: Default::default(),
                cancel: Default::default(),
            });
        }
        "grid" => {
            st.tabs.active_mut().view = View::Grid;
            select(&mut st, &three[1..2]);
        }
        "menu" => {
            select(&mut st, &three[..1]);
            let items = menus::context(&st, true);
            st.menu = Some(Menu { items, at: (470.0, 210.0), width: 232.0, focus: Some(0) });
        }
        "details" => {
            st.config.details = true;
            select(&mut st, &three[..1]);
        }
        "rename" => {
            select(&mut st, &["Kế hoạch ra mắt.docx"]);
            let name = "Kế hoạch ra mắt.docx";
            let mut field = TextBox::new(name);
            (field.anchor, field.caret) = (0, files_core::names::stem_len(name, false));
            st.rename = Some(Rename { key: name.into(), path: st.dir().map(|d| files_core::path::join(d, name))?, field, error: None });
            st.field = Some(Field::Rename);
        }
        "deleted" => {
            let left: Vec<_> = st.folder().entries.iter().filter(|e| !three.contains(&e.name.as_str())).cloned().collect();
            st.folder_mut().set_entries(left);
            st.arrange(true);
            st.toast = Some(Toast { text: crate::words::w(lang).recycled.into(), undo: true });
        }
        "thispc" => {
            st.tabs.active_mut().go(Place::Drives);
            st.arrange(true);
        }
        "empty" => {
            st.folder_mut().set_entries(Vec::new());
            st.arrange(true);
        }
        "error" => {
            st.folder_mut().set_entries(Vec::new());
            st.folder_mut().error = Some(ReadError::Denied);
            st.arrange(true);
        }
        _ => return None,
    }
    Some(st)
}

/// Soft patches of colour, so that the glass has something behind it.
fn wallpaper(p: &mut Painter, w: f32, h: f32, dark: bool) {
    let (base, patches) = if dark { (0x161428, [0x4a2470, 0x96376a, 0x2e2056, 0x4a2470]) } else { (0xd9d6ee, [0xfbc9ae, 0xbdd0fd, 0xfab4c6, 0xc6e2ee]) };
    p.fill(rect(0.0, 0.0, w, h), 0.0, rgb(base));
    for (colour, (x, y)) in patches.into_iter().zip([(0.1, 0.1), (0.85, 0.2), (0.3, 0.95), (0.95, 0.9)]) {
        for step in 1..=24 {
            p.circle(w * x, h * y, step as f32 * w / 56.0, rgb(colour).alpha(0.07));
        }
    }
}

fn window(p: &mut Painter, st: &State) {
    let c = st.pal;
    let (w, h) = st.size;
    let all = rect(0.0, 0.0, w, h);
    p.fill(all, 10.0, c.solid);
    p.stroke(all, 10.0, 1.0, c.rim);
    let panes = st.panes();
    let flow = st.flow();
    let pane = |p: &mut Painter, at: Rect, draw: &dyn Fn(&mut Ui)| {
        p.inner(at, |p| draw(&mut Ui::new(p, c)));
    };
    pane(p, rect(0.0, 0.0, w, TOP), &|ui| views::top::paint(ui, st));
    pane(p, panes.side, &|ui| views::side::paint(ui, st, panes.side.w));
    let card = panes.card;
    pane(p, card, &|ui| views::list::card(ui, st, card.w, card.h));
    let body = st.body().offset(card.x, card.y);
    p.clip(body);
    pane(p, body, &|ui| views::list::rows(ui, st, &flow, body.w, 0.0, body.h));
    p.unclip();
    if let Some((top, len)) = thumb(0.0, flow.height, body.h, body.h - 8.0) {
        p.fill(rect(body.right() - 4.0, body.y + 4.0 + top, 3.0, len), 1.5, c.text.alpha(0.24));
    }
    if let Some(d) = panes.details {
        pane(p, d, &|ui| views::details::paint(ui, st, d.w, d.h));
    }
    let tall = views::float::HEIGHT.min(card.h);
    pane(p, rect(card.x, card.bottom() - tall, card.w, tall), &|ui| views::float::paint(ui, st, card.w, tall));
    if let Some(m) = &st.menu {
        let (mw, mh) = views::menu::size(m);
        pane(p, place_menu(m.at.0, m.at.1, mw, mh, st.size), &|ui| views::menu::paint(ui, m));
    }
}

/// `view out.png [light] [vi|en] [scale=2]`.
pub fn run(args: &[String]) -> Result<()> {
    let [view, out, rest @ ..] = args else {
        return Err(Error::new(E_INVALIDARG, format!("files --render <view> out.png [light] [vi|en] [scale=2]; views: {VIEWS}")));
    };
    let (mut look, mut lang, mut scale) = (Look::default(), Lang::Vi, 2.0f32);
    for a in rest {
        match a.as_str() {
            "light" => look.dark = false,
            "vi" => lang = Lang::Vi,
            "en" => lang = Lang::En,
            other => scale = other.strip_prefix("scale=").and_then(|s| s.parse().ok()).filter(|s| (0.5..=4.0).contains(s)).ok_or_else(|| Error::new(E_INVALIDARG, format!("unknown: {other}")))?,
        }
    }
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
    let _queue = unsafe { CreateDispatcherQueueController(options)? };
    let st = scene(view, lang, look).ok_or_else(|| Error::new(E_INVALIDARG, format!("views: {VIEWS}")))?;
    let gfx = Gfx::new()?;
    let (w, h) = (st.size.0 + 2.0 * AROUND, st.size.1 + 2.0 * AROUND);
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let bgra = gfx.offscreen(pw, ph, scale, |p| {
        wallpaper(p, w, h, st.look.dark);
        for i in 1..=6 {
            let grow = i as f32 * 3.0;
            let under = rect(AROUND, AROUND, st.size.0, st.size.1).inset(-grow, -grow).offset(0.0, 8.0);
            p.fill(under, 10.0 + grow, Color::BLACK.alpha(if st.look.dark { 0.06 } else { 0.025 }));
        }
        p.inner(rect(AROUND, AROUND, st.size.0, st.size.1), |p| window(p, &st));
    })?;
    png::write(std::path::Path::new(out), pw, ph, &bgra).map_err(|e| Error::new(E_INVALIDARG, format!("{out}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_view_can_be_set_up() {
        for view in VIEWS.split(' ') {
            assert!(scene(view, Lang::En, Look::default()).is_some(), "{view}");
        }
        assert!(scene("nothing", Lang::Vi, Look::default()).is_none());
    }
}
