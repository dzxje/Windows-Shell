//! What screen readers see: a list of named places, from a copy of what is shown that is made after every repaint.
//! Adapted from the shell's provider.
// The names of the constants come from Windows.
#![allow(non_upper_case_globals)]
use crate::os::util::{hwnd, id as handle};
use crate::state::{Act, Role, Spot};
use crate::win::{self, Ev};
use smooth_shapes::Rect;
use std::cell::RefCell;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_NULL};

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Press(Act),
    Focus(Act),
}

struct Node {
    name: String,
    role: Role,
    act: Act,
    /// In pixels of the client area.
    r: Rect,
}

#[derive(Default)]
struct Snap {
    window: isize,
    nodes: Vec<Node>,
    focus: Option<usize>,
}

thread_local! {
    static SNAP: RefCell<Rc<Snap>> = RefCell::default();
}
fn snap() -> Rc<Snap> {
    SNAP.with_borrow(|s| s.clone())
}

/// Copies what is shown now. `spots` are in DIPs of the client area.
pub fn publish<'a>(window: isize, scale: f32, spots: impl Iterator<Item = &'a Spot>, focus: Option<&Act>) {
    let nodes: Vec<Node> = spots.filter(|s| !s.label.is_empty()).map(|s| Node { name: s.label.clone(), role: s.role, act: s.act.clone(), r: s.r.scaled(scale) }).collect();
    let focus = focus.and_then(|a| nodes.iter().position(|n| n.act == *a));
    let before = snap();
    let moved = focus.and_then(|i| nodes.get(i)).map(|n| &n.name) != before.focus.and_then(|i| before.nodes.get(i)).map(|n| &n.name);
    SNAP.set(Rc::new(Snap { window, nodes, focus }));
    if let Some(at) = focus.filter(|_| moved && unsafe { UiaClientsAreListening() }.as_bool()) {
        let item: IRawElementProviderSimple = Item { id: at }.into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&item, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// Says something that has no place of its own, such as that files went to the Recycle Bin.
pub fn announce(text: &str) {
    if text.is_empty() || snap().window == 0 || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let root: IRawElementProviderSimple = Root.into();
    unsafe {
        let _ = UiaRaiseNotificationEvent(&root, NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("files"));
    }
}

/// The window is about to go.
pub fn forget(window: isize) {
    SNAP.set(Rc::default());
    unsafe {
        UiaReturnRawElementProvider(hwnd(window), WPARAM(0), LPARAM(0), None);
    }
}

pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId || snap().window != handle(h) {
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
        let _ = ClientToScreen(hwnd(snap().window), &mut p);
    }
    (p.x as f32, p.y as f32)
}
fn ask(a: Ask) {
    win::push(Ev::Ask(a));
    // The question may have come in the middle of waiting; look at the list again.
    unsafe {
        let _ = PostMessageW(Some(hwnd(snap().window)), WM_NULL, WPARAM(0), LPARAM(0));
    }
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
            UIA_NamePropertyId => VARIANT::from("Smooth Files"),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(snap().window)) }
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
        to.map(|id| Item { id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut w = RECT::default();
        unsafe { GetWindowRect(hwnd(snap().window), &mut w)? };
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
        snap().nodes.iter().rposition(|n| n.r.contains(x, y)).map(|id| Item { id }.into()).ok_or(Error::empty())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        snap().focus.map(|id| Item { id }.into()).ok_or(Error::empty())
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, ISelectionItemProvider)]
struct Item {
    id: usize,
}
impl Item {
    fn get<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> {
        snap().nodes.get(self.id).map(f).ok_or_else(missing)
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.get(|n| n.role)?;
        match (p, role) {
            (UIA_InvokePatternId, _) => IInvokeProvider::from(Item { id: self.id }).cast(),
            (UIA_SelectionItemPatternId, Role::Choice(_) | Role::Item(_)) => ISelectionItemProvider::from(Item { id: self.id }).cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focus = snap().focus == Some(self.id);
        self.get(|n| match p {
            UIA_NamePropertyId => VARIANT::from(n.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    Role::Button => UIA_ButtonControlTypeId,
                    Role::Choice(_) => UIA_RadioButtonControlTypeId,
                    Role::Item(_) => UIA_ListItemControlTypeId,
                    Role::Field => UIA_EditControlTypeId,
                }
                .0,
            ),
            UIA_IsKeyboardFocusablePropertyId | UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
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
        let n = snap().nodes.len();
        let to = match d {
            NavigateDirection_Parent => return Ok(Root.into()),
            NavigateDirection_NextSibling => Some(self.id + 1).filter(|i| *i < n),
            NavigateDirection_PreviousSibling => self.id.checked_sub(1),
            _ => None,
        };
        to.map(|id| Item { id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.id as i32].iter().enumerate() {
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
        let act = self.get(|n| n.act.clone())?;
        ask(Ask::Focus(act));
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root.into())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        let act = self.get(|n| n.act.clone())?;
        ask(Ask::Press(act));
        Ok(())
    }
}
impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        let act = self.get(|n| n.act.clone())?;
        ask(Ask::Focus(act));
        Ok(())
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
