//! A menu: of a file, of the folder, or of the sorting.
use super::Ui;
use crate::state::{Item, Menu};
use smooth_shapes::{rect, Rect};

const ITEM: f32 = 31.0;
const LINE: f32 = 9.0;
/// Room around the menu for its shadow.
pub const SHADOW: f32 = 18.0;

pub fn size(m: &Menu) -> (f32, f32) {
    let lines = m.items.iter().filter(|i| i.line).count() as f32;
    (m.width, 12.0 + ITEM * m.items.len() as f32 + LINE * lines)
}

/// Where each item is, from the menu's corner.
fn places(items: &[Item], width: f32) -> impl Iterator<Item = (usize, Rect)> + '_ {
    let mut y = 6.0;
    items.iter().enumerate().map(move |(i, item)| {
        if item.line {
            y += LINE;
        }
        let r = rect(6.0, y, width - 12.0, ITEM);
        y += ITEM;
        (i, r)
    })
}

/// Painted with the menu's corner at (0, 0).
pub fn paint(ui: &mut Ui, m: &Menu) {
    let (w, h) = size(m);
    ui.floating(rect(0.0, 0.0, w, h), 14.0);
    for (i, r) in places(&m.items, w) {
        let item = &m.items[i];
        if item.line {
            ui.line(r.x + 8.0, r.y - 5.0, r.w - 16.0);
        }
        if m.focus == Some(i) {
            ui.p.fill(r, 9.0, ui.c.glow);
            ui.p.stroke(r, 9.0, 1.0, ui.c.line);
        }
        let ink = if item.off { ui.c.faint } else { ui.c.text };
        let mut x = r.x + 10.0;
        if let Some(g) = item.glyph {
            ui.icon(g, rect(x, r.y, 16.0, r.h), 14.0, ink);
            x += 27.0;
        }
        ui.text(&item.label, rect(x, r.y, r.right() - x - 10.0, r.h), 13.0, 400, ink);
        if !item.hint.is_empty() {
            ui.right(item.hint, rect(r.x, r.y, r.w - 10.0, r.h), 12.0, 400, ui.c.dim);
        }
        if item.chosen == Some(true) {
            ui.p.circle(r.right() - 14.0, r.cy(), 4.0, ui.c.accent);
        }
        if !item.off {
            ui.spot(r, item.act.clone(), &item.label, Some(9.0));
        }
    }
}
