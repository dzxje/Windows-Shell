//! Dropping things on the desktop. What that means is decided by the shell: by the item under the pointer, or the desktop folder.
use crate::view;
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::{POINT, POINTL};
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};

#[implement(IDropTarget)]
pub struct Target {
    window: isize,
    /// Draws the dragged picture under the pointer.
    helper: Option<IDropTargetHelper>,
    data: RefCell<Option<IDataObject>>,
    /// The item under the pointer, none for the empty desktop, and who takes what is let go there.
    over: RefCell<Option<(Option<String>, IDropTarget)>>,
    /// What the source allows.
    allowed: Cell<DROPEFFECT>,
}

pub fn register(window: isize) -> Result<()> {
    let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
    let t: IDropTarget = Target { window, helper, data: RefCell::default(), over: RefCell::default(), allowed: Cell::default() }.into();
    unsafe { RegisterDragDrop(smooth_platform::util::hwnd(window), &t) }
}
pub fn revoke(window: isize) {
    let _ = unsafe { RevokeDragDrop(smooth_platform::util::hwnd(window)) };
}

impl Target {
    fn leave(&self) {
        if let Some((_, t)) = self.over.take() {
            let _ = unsafe { t.DragLeave() };
        }
        view::lit(None);
    }
    /// Finds who is under the pointer now and asks what would happen.
    fn look(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL) -> DROPEFFECT {
        let mut effect = self.allowed.get();
        let item = view::droppable(self.window, pt.x, pt.y);
        if item.is_none() && view::dragging() {
            // Our own icons on the empty desktop only change their places.
            self.leave();
            return DROPEFFECT_MOVE;
        }
        let same = self.over.borrow().as_ref().is_some_and(|o| o.0 == item);
        if same {
            let t = self.over.borrow().as_ref().map(|o| o.1.clone());
            let ok = t.is_some_and(|t| unsafe { t.DragOver(keys, *pt, &mut effect) }.is_ok());
            return if ok { effect } else { DROPEFFECT_NONE };
        }
        self.leave();
        let Some(data) = self.data.borrow().clone() else { return DROPEFFECT_NONE };
        let Ok(t) = view::target(self.window, item.as_deref()) else { return DROPEFFECT_NONE };
        if unsafe { t.DragEnter(&data, keys, *pt, &mut effect) }.is_err() {
            return DROPEFFECT_NONE;
        }
        view::lit(item.as_deref());
        self.over.replace(Some((item, t)));
        effect
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.allowed.set(unsafe { *effect });
        self.data.replace(data.cloned());
        let e = self.look(keys, pt);
        unsafe {
            *effect = e;
            if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
                let _ = h.DragEnter(smooth_platform::util::hwnd(self.window), d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.allowed.set(unsafe { *effect });
        let e = self.look(keys, pt);
        unsafe {
            *effect = e;
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.leave();
        self.data.take();
        if let Some(h) = &self.helper {
            let _ = unsafe { h.DragLeave() };
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.allowed.set(unsafe { *effect });
        self.data.replace(data.cloned());
        let mut e = self.look(keys, pt);
        if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
            let _ = unsafe { h.Drop(d, &POINT { x: pt.x, y: pt.y }, e) };
        }
        // Nothing of ours is borrowed while the shell works: it may ask questions, and those bring messages.
        match self.over.take() {
            Some((item, t)) => {
                if item.is_none() {
                    view::coming(self.window, pt.x, pt.y);
                }
                if let Some(d) = data.as_ref() {
                    let mut out = self.allowed.get();
                    e = if unsafe { t.Drop(d, keys, *pt, &mut out) }.is_ok() { out } else { DROPEFFECT_NONE };
                }
            }
            None if view::dragging() && e == DROPEFFECT_MOVE => {
                view::moved(self.window, pt.x, pt.y);
                // A source told that its files were moved might delete them.
                e = DROPEFFECT_NONE;
            }
            None => e = DROPEFFECT_NONE,
        }
        self.data.take();
        view::lit(None);
        unsafe { *effect = e };
        Ok(())
    }
}
