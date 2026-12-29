//! The tree of visuals in the window: the glass, a layer for every pane, the strips of the list, and the few things that
//! move on their own. Panes are repainted one by one; scrolling only moves the strips.
use crate::os::util::hwnd;
use crate::state::{Spot, State};
use crate::views::{self, Ui};
use files_core::layout::{place_menu, thumb, Flow, TITLE, TOP};
use smooth_compose::parts::{Caret, Frame};
use smooth_compose::{Backdrop, Gfx, Glass, GlassStyle, Layer, Shape};
use smooth_motion::Spring;
use smooth_shapes::{rect, Rect};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What needs painting again.
pub const TOP_PANE: u32 = 1;
pub const SIDE: u32 = 2;
pub const CARD: u32 = 4;
pub const LIST: u32 = 8;
pub const DETAILS: u32 = 16;
pub const FLOAT: u32 = 32;
pub const MENU: u32 = 64;
pub const ALL: u32 = 127;

/// The panes, the topmost first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Menu,
    Float,
    Details,
    Top,
    Side,
    Card,
}
const PANES: usize = 6;

/// The height of one painted strip of the list.
const TILE: f32 = 512.0;

pub struct Screen {
    pub gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    glass: Glass,
    style: GlassStyle,
    layers: [Layer; PANES],
    /// Clips the strips to the part of the card that scrolls.
    list: ContainerVisual,
    tiles: BTreeMap<usize, Layer>,
    thumb: SpriteVisual,
    hover: Frame,
    band: Frame,
    caret: Caret,
    spots: [Vec<Spot>; PANES],
    /// The caret of a field in a pane, in the window, and that of the name being edited, in the folder's own height.
    top_caret: Option<Rect>,
    list_caret: Option<Rect>,
    pub menu_rect: Rect,
    pub scale: f32,
    /// The scale the glass was made for.
    styled: f32,
    animations: bool,
}

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn place(layer: &Layer, x: f32, y: f32, scale: f32) -> Result<()> {
    layer.visual.SetOffset(v3((x * scale).round(), (y * scale).round()))
}

fn scroll_spring() -> Spring {
    Spring::new(30.0, 1.0)
}

impl Screen {
    /// The calling thread needs a dispatcher queue.
    pub fn new(window: isize, st: &State, scale: f32) -> Result<Screen> {
        let gfx = Gfx::new()?;
        let c = gfx.compositor.clone();
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(window), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let glass = Glass::new(&gfx, (1.0, 1.0))?;
        root.Children()?.InsertAtTop(&glass.root)?;
        let style = GlassStyle::new(&gfx, Backdrop::Solid, scale, 0.0)?;
        let layers = [gfx.layer()?, gfx.layer()?, gfx.layer()?, gfx.layer()?, gfx.layer()?, gfx.layer()?];
        let list = c.CreateContainerVisual()?;
        list.SetClip(&c.CreateInsetClip()?)?;
        let thumb = c.CreateSpriteVisual()?;
        let hover = Frame::new(&gfx, (1.0, 1.0), 0.0, st.pal.glow)?;
        let band = Frame::new(&gfx, (1.0, 1.0), 0.0, st.pal.accent.alpha(0.18))?;
        let caret = Caret::new(&gfx, st.pal.text)?;
        caret.visual.SetIsVisible(false)?;
        let kids = glass.content.Children()?;
        for p in [Pane::Top, Pane::Side, Pane::Card] {
            kids.InsertAtTop(&layers[p as usize].visual)?;
        }
        kids.InsertAtTop(&list)?;
        kids.InsertAtTop(&band.visual)?;
        kids.InsertAtTop(&thumb)?;
        for p in [Pane::Details, Pane::Float, Pane::Menu] {
            kids.InsertAtTop(&layers[p as usize].visual)?;
        }
        kids.InsertAtTop(&hover.visual)?;
        kids.InsertAtTop(&caret.visual)?;
        layers[Pane::Menu as usize].visual.SetIsVisible(false)?;
        Ok(Screen {
            gfx,
            _target: target,
            root,
            glass,
            style,
            layers,
            list,
            tiles: BTreeMap::new(),
            thumb,
            hover,
            band,
            caret,
            spots: Default::default(),
            top_caret: None,
            list_caret: None,
            menu_rect: Rect::default(),
            scale,
            styled: 0.0,
            animations: st.look.animations,
        })
    }

    /// After the colours or the transparency changed.
    pub fn restyle(&mut self, st: &State) -> Result<()> {
        let backdrop = if st.look.solid { Backdrop::Solid } else { Backdrop::Live };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, 0.0)?;
        self.styled = self.scale;
        self.glass.style(&self.style, &st.pal)?;
        self.animations = st.look.animations;
        self.hover.color(&self.gfx, st.pal.glow)?;
        self.band.color(&self.gfx, st.pal.accent.alpha(0.18))?;
        let brush = self.gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(st.pal.text.alpha(0.24)))?;
        self.thumb.SetBrush(&brush)?;
        self.caret.visual.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(st.pal.text))?)
    }

    /// `w` and `h` in pixels.
    pub fn resize(&mut self, st: &State, w: f32, h: f32, scale: f32) -> Result<()> {
        self.scale = scale;
        self.root.SetSize(v2(w, h))?;
        self.glass.resize_overlay(w, h)?;
        if self.styled != scale {
            self.restyle(st)?;
        }
        // Windows rounds the corners of the window itself; the rim follows them.
        let radius = if st.maximised { 0.0 } else { 8.0 * scale };
        self.glass.move_to(Shape { rect: rect(0.0, 0.0, w, h), radius }, None)?;
        self.glass.show()?;
        self.hover.visual.SetSize(v2(w, h))?;
        self.band.visual.SetSize(v2(w, h))?;
        self.hover.hide(Duration::ZERO)?;
        self.tiles.clear();
        self.list.Children()?.RemoveAll()
    }

    fn paint_pane(&mut self, pane: Pane, st: &State, at: Rect, draw: impl FnOnce(&mut Ui)) -> Result<()> {
        let layer = &self.layers[pane as usize];
        let mut spots = Vec::new();
        let mut caret = None;
        let c = st.pal;
        layer.paint(at.w.max(1.0), at.h.max(1.0), self.scale, |p| {
            let mut ui = Ui::new(p, c);
            draw(&mut ui);
            spots = ui.spots;
            caret = ui.caret;
        })?;
        place(layer, at.x, at.y, self.scale)?;
        layer.visual.SetIsVisible(true)?;
        for s in &mut spots {
            s.r = s.r.offset(at.x, at.y);
        }
        self.spots[pane as usize] = spots;
        if pane == Pane::Top {
            self.top_caret = caret.map(|r| r.offset(at.x, at.y));
        }
        Ok(())
    }

    fn hide_pane(&mut self, pane: Pane) -> Result<()> {
        self.spots[pane as usize].clear();
        self.layers[pane as usize].visual.SetIsVisible(false)
    }

    pub fn paint(&mut self, dirty: u32, st: &State, flow: &Flow) -> Result<()> {
        let panes = st.panes();
        let (w, _) = st.size;
        if dirty & TOP_PANE != 0 {
            self.paint_pane(Pane::Top, st, rect(0.0, 0.0, w, TOP), |ui| views::top::paint(ui, st))?;
        }
        if dirty & SIDE != 0 {
            self.paint_pane(Pane::Side, st, panes.side, |ui| views::side::paint(ui, st, panes.side.w))?;
        }
        if dirty & CARD != 0 {
            let card = panes.card;
            self.paint_pane(Pane::Card, st, card, |ui| views::list::card(ui, st, card.w, card.h))?;
        }
        if dirty & LIST != 0 {
            self.tiles_at(st, flow, st.tabs.active().scroll, None, true)?;
        }
        if dirty & DETAILS != 0 {
            match panes.details {
                Some(d) => self.paint_pane(Pane::Details, st, d, |ui| views::details::paint(ui, st, d.w, d.h))?,
                None => self.hide_pane(Pane::Details)?,
            }
        }
        if dirty & FLOAT != 0 {
            let c = panes.card;
            let tall = views::float::HEIGHT.min(c.h);
            let at = rect(c.x, c.bottom() - tall, c.w, tall);
            self.paint_pane(Pane::Float, st, at, |ui| views::float::paint(ui, st, at.w, at.h))?;
        }
        if dirty & MENU != 0 {
            self.paint_menu(st)?;
        }
        Ok(())
    }

    fn paint_menu(&mut self, st: &State) -> Result<()> {
        let Some(m) = &st.menu else {
            self.menu_rect = Rect::default();
            return self.hide_pane(Pane::Menu);
        };
        let (w, h) = views::menu::size(m);
        let at = place_menu(m.at.0, m.at.1, w, h, st.size);
        let was = self.menu_rect;
        self.menu_rect = at;
        let pad = views::menu::SHADOW;
        let layer = &self.layers[Pane::Menu as usize];
        let c = st.pal;
        let mut spots = Vec::new();
        layer.paint(w + 2.0 * pad, h + 2.0 * pad, self.scale, |p| {
            p.inner(rect(pad, pad, w, h), |p| {
                let mut ui = Ui::new(p, c);
                views::menu::paint(&mut ui, m);
                spots = ui.spots;
            });
        })?;
        place(layer, at.x - pad, at.y - pad, self.scale)?;
        layer.visual.SetIsVisible(true)?;
        for s in &mut spots {
            s.r = s.r.offset(at.x, at.y);
        }
        self.spots[Pane::Menu as usize] = spots;
        // It grows from where it was asked for when it appears, not when the focus moves in it.
        if was.w == 0.0 && self.animations {
            layer.visual.SetCenterPoint(v3((m.at.0 - at.x + pad) * self.scale, (m.at.1 - at.y + pad) * self.scale))?;
            let time = Duration::from_millis(140);
            smooth_compose::glass::fade(&layer.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
            smooth_compose::glass::zoom(&layer.visual, Some(0.95), 1.0, time)?;
        }
        Ok(())
    }

    /// Moves the strips to a scroll position and paints the ones that are missing, or all of them. `from` is where the
    /// list was, for it to glide from.
    pub fn tiles_at(&mut self, st: &State, flow: &Flow, scroll: f32, from: Option<f32>, repaint: bool) -> Result<()> {
        let panes = st.panes();
        let body = st.body().offset(panes.card.x, panes.card.y);
        let k = self.scale;
        self.list.SetOffset(v3((body.x * k).round(), (body.y * k).round()))?;
        self.list.SetSize(v2((body.w * k).round(), (body.h * k).round()))?;
        let from = from.filter(|f| self.animations && (f - scroll).abs() <= body.h && *f != scroll);
        let low = from.map_or(scroll, |f| f.min(scroll)).max(0.0);
        let high = from.map_or(scroll, |f| f.max(scroll)) + body.h;
        let first = (low / TILE) as usize;
        let last = ((high / TILE) as usize).min((flow.height / TILE) as usize).max(first);
        let kids = self.list.Children()?;
        // One more strip is kept on each side, so that going back and forth paints nothing.
        let keep = first.saturating_sub(1)..=last + 1;
        let gone: Vec<usize> = self.tiles.keys().copied().filter(|i| !keep.contains(i) || (repaint && !(first..=last).contains(i))).collect();
        for i in gone {
            if let Some(t) = self.tiles.remove(&i) {
                kids.Remove(&t.visual)?;
            }
        }
        let mut made = Vec::new();
        for i in first..=last {
            let new = !self.tiles.contains_key(&i);
            if new {
                let layer = self.gfx.layer()?;
                kids.InsertAtTop(&layer.visual)?;
                self.tiles.insert(i, layer);
                made.push(i);
            }
            if new || repaint {
                let top = i as f32 * TILE;
                let c = st.pal;
                let mut caret = None;
                self.tiles[&i].paint(body.w.max(1.0), TILE, k, |p| {
                    let mut ui = Ui::new(p, c);
                    views::list::rows(&mut ui, st, flow, body.w, top, TILE);
                    caret = ui.caret;
                })?;
                if let Some(r) = caret {
                    self.list_caret = Some(r.offset(0.0, top));
                }
            }
        }
        if st.rename.is_none() {
            self.list_caret = None;
        }
        for (&i, t) in &self.tiles {
            let y = ((i as f32 * TILE - scroll) * k).round();
            match from {
                Some(f) => {
                    // A strip that was just made starts where it would have been; the others go on from where they are.
                    if made.contains(&i) {
                        smooth_compose::parts::glide(&t.visual, 0.0, ((i as f32 * TILE - f) * k).round(), None)?;
                    }
                    smooth_compose::parts::glide(&t.visual, 0.0, y, Some(scroll_spring()))?;
                }
                None => smooth_compose::parts::glide(&t.visual, 0.0, y, None)?,
            }
        }
        self.scrollbar(body, flow, scroll)
    }

    fn scrollbar(&self, body: Rect, flow: &Flow, scroll: f32) -> Result<()> {
        let Some((top, len)) = thumb(scroll, flow.height, body.h, body.h - 8.0) else { return self.thumb.SetIsVisible(false) };
        let k = self.scale;
        self.thumb.SetOffset(v3(((body.right() - 6.0) * k).round(), ((body.y + 4.0 + top) * k).round()))?;
        self.thumb.SetSize(v2((3.0 * k).round().max(2.0), (len * k).round()))?;
        self.thumb.SetIsVisible(true)
    }

    /// The highlight under the pointer: a place in the window and how round it is.
    pub fn hover(&self, at: Option<(Rect, f32)>) -> Result<()> {
        let k = self.scale;
        match at {
            Some((r, q)) if r.w > 0.0 && r.h > 0.0 => self.hover.go(r.scaled(k), q * k, None, Duration::from_millis(if self.animations { 90 } else { 0 })),
            _ => self.hover.hide(Duration::ZERO),
        }
    }

    /// The rectangle being dragged over the list.
    pub fn band(&self, at: Option<Rect>) -> Result<()> {
        match at {
            Some(r) => self.band.go(r.scaled(self.scale), 4.0 * self.scale, None, Duration::ZERO),
            None => self.band.hide(Duration::ZERO),
        }
    }

    /// Where the caret is, in the window.
    pub fn caret_at(&self, st: &State) -> Option<Rect> {
        match st.field? {
            crate::state::Field::Rename => {
                let card = st.panes().card;
                let body = st.body().offset(card.x, card.y);
                let r = self.list_caret?.offset(body.x, body.y - st.tabs.active().scroll);
                (r.y >= body.y && r.bottom() <= body.bottom()).then_some(r)
            }
            _ => self.top_caret,
        }
    }
    pub fn place_caret(&self, at: Option<Rect>) -> Result<()> {
        match at {
            Some(r) => {
                self.caret.place(r.scaled(self.scale))?;
                self.caret.visual.SetIsVisible(true)
            }
            None => self.caret.visual.SetIsVisible(false),
        }
    }

    pub fn spots(&self, pane: Pane) -> &[Spot] {
        &self.spots[pane as usize]
    }
    /// The topmost spot of a pane at a point.
    pub fn spot_in(&self, pane: Pane, x: f32, y: f32) -> Option<&Spot> {
        self.spots(pane).iter().rev().find(|s| s.r.contains(x, y))
    }
    pub fn all_spots(&self) -> impl Iterator<Item = &Spot> {
        self.spots.iter().rev().flatten()
    }
    /// Spots of the title bar, which must not move the window.
    pub fn title_spots(&self) -> impl Iterator<Item = &Spot> {
        self.spots(Pane::Top).iter().filter(|s| s.r.y < TITLE)
    }
}
