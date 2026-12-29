//! What screen readers see: a list of named places, from a copy of what is shown that is made after every repaint.
//! Adapted from the provider of the file manager.
//!
//! A place is known by what a click on it would do, not by where it stands in the list: a list that is sorted anew every
//! second must never make a screen reader press the wrong row.
// The names of the constants come from Windows.
#![allow(non_upper_case_globals)]
use crate::ui::{Role, Spot};
use crate::win::{self, Ev};
use smooth_shapes::Rect;
use std::any::Any;
use std::cell::RefCell;
use std::fmt::Debug;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

struct Node {
    key: String,
    name: String,
    role: Role,
    act: Rc<dyn Any>,
    /// In pixels of the client area.
    r: Rect,
}

#[derive(Default)]
struct Snap {
    window: isize,
    /// The name of the window.
    title: String,
    nodes: Vec<Node>,
    focus: Option<String>,
}

impl Snap {
    fn at(&self, key: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.key == key)
    }
}

thread_local! {
    static SNAP: RefCell<Rc<Snap>> = RefCell::default();
}
fn snap() -> Rc<Snap> {
    SNAP.with_borrow(|s| s.clone())
}
fn window() -> HWND {
    HWND(snap().window as _)
}

/// Copies what is shown now. `spots` are in DIPs of the client area.
pub fn publish<A: Clone + Debug + 'static>(h: HWND, title: &str, scale: f32, spots: &[Spot<A>], focus: Option<&A>) {
    let mut nodes: Vec<Node> = Vec::new();
    // Later places lie above earlier ones; of two that do the same, the one on top counts.
    for s in spots.iter().rev().filter(|s| !s.name.is_empty()) {
        let key = format!("{:?}", s.act);
        if !nodes.iter().any(|n| n.key == key) {
            nodes.push(Node { key, name: s.name.clone(), role: s.role, act: Rc::new(s.act.clone()), r: s.r.scaled(scale) });
        }
    }
    nodes.reverse();
    let focus = focus.map(|a| format!("{a:?}")).filter(|k| nodes.iter().any(|n| n.key == *k));
    let moved = focus != snap().focus;
    SNAP.set(Rc::new(Snap { window: h.0 as isize, title: title.into(), nodes, focus: focus.clone() }));
    if let Some(key) = focus.filter(|_| moved && unsafe { UiaClientsAreListening() }.as_bool()) {
        let item: IRawElementProviderSimple = Item { key }.into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&item, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Says something that has no place of its own, such as that a switch did not move.
pub fn announce(text: &str) {
    if text.is_empty() || snap().window == 0 || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let root: IRawElementProviderSimple = Root.into();
    unsafe {
        let _ = UiaRaiseNotificationEvent(&root, NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("note"));
    }
}

/// The window is about to go.
pub(crate) fn forget(h: HWND) {
    if snap().window != h.0 as isize {
        return;
    }
    SNAP.set(Rc::default());
    unsafe {
        UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None);
    }
}

pub(crate) fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId || snap().window != h.0 as isize {
        return None;
    }
    let root: IRawElementProviderSimple = Root.into();
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &root) })
}

fn missing() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
/// "There is none" is not an error, but this is how it is said.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}
fn origin() -> (f32, f32) {
    let mut p = POINT::default();
    unsafe {
        let _ = ClientToScreen(window(), &mut p);
    }
    (p.x as f32, p.y as f32)
}
fn item(i: usize) -> Option<IRawElementProviderFragment> {
    snap().nodes.get(i).map(|n| Item { key: n.key.clone() }.into())
}
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root;

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(snap().title.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(window()) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let n = snap().nodes.len();
        let to = match d {
            NavigateDirection_FirstChild => (n > 0).then_some(0),
            NavigateDirection_LastChild => n.checked_sub(1),
            _ => None,
        };
        to.and_then(item).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut w = RECT::default();
        unsafe { GetWindowRect(window(), &mut w)? };
        Ok(UiaRect { left: w.left as f64, top: w.top as f64, width: (w.right - w.left) as f64, height: (w.bottom - w.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root.into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (ox, oy) = origin();
        let (x, y) = (x as f32 - ox, y as f32 - oy);
        // Later places lie above earlier ones.
        snap().nodes.iter().rposition(|n| n.r.contains(x, y)).and_then(item).ok_or(Error::empty())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let s = snap();
        s.focus.as_ref().and_then(|k| s.at(k)).and_then(item).ok_or(Error::empty())
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, ISelectionItemProvider, IToggleProvider)]
struct Item {
    key: String,
}
impl Item {
    fn get<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> {
        let s = snap();
        s.nodes.iter().find(|n| n.key == self.key).map(f).ok_or_else(missing)
    }
    fn again(&self) -> Item {
        Item { key: self.key.clone() }
    }
    /// Asked for only; it happens after this call has returned.
    fn ask(&self, event: fn(Rc<dyn Any>) -> Ev) -> Result<()> {
        let act = self.get(|n| n.act.clone())?;
        win::post(window(), event(act));
        Ok(())
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.get(|n| n.role)?;
        match (p, role) {
            (UIA_InvokePatternId, Role::Button | Role::Choice(_) | Role::Item(_) | Role::Edit) => IInvokeProvider::from(self.again()).cast(),
            (UIA_SelectionItemPatternId, Role::Choice(_) | Role::Item(_)) => ISelectionItemProvider::from(self.again()).cast(),
            (UIA_TogglePatternId, Role::Switch(_)) => IToggleProvider::from(self.again()).cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focus = snap().focus.as_deref() == Some(&self.key);
        self.get(|n| match p {
            UIA_NamePropertyId => VARIANT::from(n.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    Role::Button | Role::Switch(_) => UIA_ButtonControlTypeId,
                    Role::Choice(_) => UIA_RadioButtonControlTypeId,
                    Role::Item(_) => UIA_ListItemControlTypeId,
                    Role::Slider => UIA_SliderControlTypeId,
                    Role::Edit => UIA_EditControlTypeId,
                    Role::Text => UIA_TextControlTypeId,
                }
                .0,
            ),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.role != Role::Text),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if d == NavigateDirection_Parent {
            return Ok(Root.into());
        }
        let at = snap().at(&self.key).ok_or_else(missing)?;
        let to = match d {
            NavigateDirection_NextSibling => Some(at + 1),
            NavigateDirection_PreviousSibling => at.checked_sub(1),
            _ => None,
        };
        to.and_then(item).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The same for as long as the place does the same thing.
        let hash = self.key.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) as i32;
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, hash].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), v as *const i32 as _)?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (ox, oy) = origin();
        self.get(|n| UiaRect { left: (ox + n.r.x) as f64, top: (oy + n.r.y) as f64, width: n.r.w as f64, height: n.r.h as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.ask(Ev::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root.into())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.ask(Ev::Invoke)
    }
}
impl IToggleProvider_Impl for Item_Impl {
    fn Toggle(&self) -> Result<()> {
        self.ask(Ev::Invoke)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        self.get(|n| if n.role == Role::Switch(true) { ToggleState_On } else { ToggleState_Off })
    }
}
impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        self.ask(Ev::Invoke)
    }
    fn AddToSelection(&self) -> Result<()> {
        Ok(())
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.get(|n| BOOL::from(matches!(n.role, Role::Choice(true) | Role::Item(true))))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
