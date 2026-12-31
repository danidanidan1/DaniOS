//! danibar.dll: makes the Windows 11 taskbar background see-through. Explorer loads it through the official XAML diagnostics door.
//! It looks for the two background rectangles of the taskbar, sets their opacity to 0, then stops listening: no work and no timer afterwards.
#![allow(non_snake_case, clippy::missing_safety_doc)]
use std::{cell::RefCell, ffi::c_void, sync::atomic::{AtomicBool, AtomicIsize, Ordering::*}};
use windows::core::{implement, interface, w, IUnknown, IUnknown_Vtbl, Interface, Result, GUID, HRESULT};
use windows::Win32::Foundation::*;
use windows::Win32::System::{Com::{IClassFactory, IClassFactory_Impl}, LibraryLoader::*, Ole::{IObjectWithSite, IObjectWithSite_Impl}};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLSID: GUID = GUID::from_u128(0x8d2c6a51_3f0e_4b7a_9c1d_da11ba40c1ea);
const FOUND: u32 = WM_APP;
const SWITCH: u32 = WM_APP + 1;

#[repr(C)] #[derive(Clone, Copy)] pub struct Relation { parent: u64, child: u64, index: u32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Source { file: *const u16, line: u32, col: u32, pos: u32, hash: *const u16 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Element { handle: u64, src: Source, ty: *const u16, name: *const u16, children: u32 }

#[interface("AA7A8931-80E4-4FEC-8F3B-553F87B4966E")] unsafe trait ITreeCallback: IUnknown { unsafe fn OnVisualTreeChange(&self, r: Relation, e: Element, m: i32) -> HRESULT; }
#[interface("BAD9EB88-AE77-4397-B948-5FA2DB0A19EA")] unsafe trait ITreeCallback2: ITreeCallback { unsafe fn OnElementStateChanged(&self, e: u64, s: i32, c: *const u16) -> HRESULT; }
#[interface("A593B11A-D17F-48BB-8F66-83910731C8A5")] unsafe trait ITreeService: IUnknown { unsafe fn Advise(&self, c: *mut c_void) -> HRESULT; unsafe fn Unadvise(&self, c: *mut c_void) -> HRESULT; }
#[interface("18C9E2B6-3F43-4116-9F2B-FF935D7770D2")] unsafe trait IDiag: IUnknown { unsafe fn a(&self) -> HRESULT; unsafe fn b(&self) -> HRESULT; unsafe fn c(&self) -> HRESULT; unsafe fn GetIInspectableFromHandle(&self, h: u64, out: *mut *mut c_void) -> HRESULT; }
#[interface("676D0BE9-B65C-41C6-BA40-58CF87F201C1")] unsafe trait IUIElement: IUnknown { unsafe fn i1(&self) -> HRESULT; unsafe fn i2(&self) -> HRESULT; unsafe fn i3(&self) -> HRESULT; unsafe fn size(&self) -> HRESULT; unsafe fn ga(&self) -> HRESULT; unsafe fn pa(&self) -> HRESULT; unsafe fn get_Opacity(&self, v: *mut f64) -> HRESULT; unsafe fn put_Opacity(&self, v: f64) -> HRESULT; }

struct Ui { site: IUnknown, watch: ITreeCallback2, parts: Vec<IUIElement>, on: bool }
thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) }); // only used on the taskbar's own thread
static WND: AtomicIsize = AtomicIsize::new(0);
static LISTENING: AtomicBool = AtomicBool::new(false);
struct Send1(ITreeService, ITreeCallback2); unsafe impl Send for Send1 {}

unsafe fn is(p: *const u16, s: &str) -> bool { if p.is_null() { return false; } let mut i = 0; for c in s.encode_utf16() { if *p.add(i) != c { return false; } i += 1; } *p.add(i) == 0 }
/// Starts or stops listening to the window tree; always from a thread of its own, otherwise explorer waits for itself.
unsafe fn listen(on: bool) {
    if LISTENING.swap(on, SeqCst) == on { return; }
    let s = UI.with(|u| u.try_borrow().ok().and_then(|u| u.as_ref().and_then(|u| Some(Send1(u.site.cast().ok()?, u.watch.clone())))));
    if let Some(s) = s { std::thread::spawn(move || { let s = s; let cb: Result<ITreeCallback> = s.1.cast(); if let Ok(cb) = cb { let _ = if on { s.0.Advise(cb.as_raw()) } else { s.0.Unadvise(cb.as_raw()) }; } }); }
}
fn paint() { UI.with(|u| if let Ok(u) = u.try_borrow() { if let Some(u) = u.as_ref() { for p in &u.parts { unsafe { let _ = p.put_Opacity(if u.on { 0.0 } else { 1.0 }); } } } }); }

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        FOUND => { paint(); SetTimer(h, 1, 4000, None); LRESULT(1) }
        WM_TIMER => { let _ = KillTimer(h, 1); listen(false); LRESULT(0) }
        SWITCH => { let on = wp.0 != 0; UI.with(|u| if let Ok(mut u) = u.try_borrow_mut() { if let Some(u) = u.as_mut() { u.on = on; if on { u.parts.clear(); } } }); paint(); if on { listen(true); SetTimer(h, 1, 8000, None); } LRESULT(1) }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

#[implement(ITreeCallback2, ITreeCallback)] struct Watch;
impl ITreeCallback_Impl for Watch_Impl {
    unsafe fn OnVisualTreeChange(&self, _r: Relation, e: Element, m: i32) -> HRESULT {
        if m == 0 && is(e.ty, "Windows.UI.Xaml.Shapes.Rectangle") && (is(e.name, "BackgroundFill") || is(e.name, "BackgroundStroke")) {
            let new = UI.with(|u| { let site = u.try_borrow().ok()?.as_ref()?.site.clone(); let d: IDiag = site.cast().ok()?; let mut p = std::ptr::null_mut(); d.GetIInspectableFromHandle(e.handle, &mut p).ok().ok()?; if p.is_null() { return None; } let i = IUnknown::from_raw(p); let x: IUIElement = i.cast().ok()?; u.try_borrow_mut().ok()?.as_mut()?.parts.push(x); Some(()) });
            if new.is_some() { let _ = PostMessageW(HWND(WND.load(SeqCst) as _), FOUND, WPARAM(0), LPARAM(0)); }
        }
        S_OK
    }
}
impl ITreeCallback2_Impl for Watch_Impl { unsafe fn OnElementStateChanged(&self, _e: u64, _s: i32, _c: *const u16) -> HRESULT { S_OK } }

#[implement(IObjectWithSite)] struct Site;
impl IObjectWithSite_Impl for Site_Impl {
    fn SetSite(&self, s: Option<&IUnknown>) -> Result<()> {
        unsafe {
            let Some(s) = s else { return Ok(()) }; if WND.load(SeqCst) != 0 { return Ok(()); }
            let inst = HMODULE(me()); let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("DaniBarControl"), ..Default::default() }; RegisterClassW(&wc);
            let h = CreateWindowExW(Default::default(), w!("DaniBarControl"), None, Default::default(), 0, 0, 0, 0, HWND_MESSAGE, None, inst, None)?; WND.store(h.0 as isize, SeqCst);
            UI.with(|u| if let Ok(mut u) = u.try_borrow_mut() { *u = Some(Ui { site: s.clone(), watch: Watch.into(), parts: vec![], on: true }); }); listen(true); SetTimer(h, 1, 15000, None); Ok(())
        }
    }
    fn GetSite(&self, _i: *const GUID, _o: *mut *mut c_void) -> Result<()> { Err(E_NOTIMPL.into()) }
}
#[implement(IClassFactory)] struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Option<&IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> { if outer.is_some() { return Err(CLASS_E_NOAGGREGATION.into()); } let u: IUnknown = Site.into(); unsafe { u.query(iid, out).ok() } }
    fn LockServer(&self, _l: BOOL) -> Result<()> { Ok(()) }
}
#[no_mangle] pub unsafe extern "system" fn DllGetClassObject(c: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT { if c.is_null() || *c != CLSID { return CLASS_E_CLASSNOTAVAILABLE; } let u: IUnknown = Factory.into(); u.query(iid, out) }
#[no_mangle] pub extern "system" fn DllCanUnloadNow() -> HRESULT { S_FALSE }
unsafe fn me() -> *mut c_void { let mut m = HMODULE::default(); let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, windows::core::PCWSTR(DllCanUnloadNow as *const u16), &mut m); m.0 }
