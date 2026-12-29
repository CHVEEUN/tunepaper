//! Displays, the layer behind the desktop icons, and the windows that sit on the desktop.
use super::MAIN;
use crate::{cover::hash, layout::{Display, Rect}};
use std::{mem::size_of, sync::atomic::{AtomicBool, Ordering}};
use windows::{core::{w, BOOL, PCWSTR}, Win32::{Devices::Display::*, Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::*, WindowsAndMessaging::*}}};

// MARK: Displays
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub at: Display,
    /// Stays the same when the display is unplugged and comes back.
    pub path: String,
    pub name: String,
}
fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HMONITOR>)).push(m);
        true.into()
    }
    let mut list: Vec<HMONITOR> = Vec::new();
    let names = names();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
        list.into_iter().filter_map(|m| {
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(m, &mut i.monitorInfo).as_bool().then_some(())?;
            let (mut dpi, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
            let device = text(&i.szDevice);
            let known = names.iter().find(|n| n.0 == device);
            let path = known.map_or(device.clone(), |n| n.1.clone());
            Some(Monitor {
                // Windows can give the same display a new handle, so go by its path.
                at: Display { id: hash(path.as_bytes()) as isize, frame: rect(i.monitorInfo.rcMonitor), work: rect(i.monitorInfo.rcWork), scale: dpi as f64 / 96., primary: i.monitorInfo.dwFlags & 1 != 0 },
                path,
                name: known.map_or(device.trim_start_matches(r"\\.\").to_string(), |n| n.2.clone()),
            })
        }).collect()
    }
}
/// Device, lasting path and product name of each connected display.
fn names() -> Vec<(String, String, String)> {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() { return vec![] }
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).is_err() { return vec![] }
        paths.iter().take(np as usize).filter_map(|p| {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id }, ..Default::default() };
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id }, ..Default::default() };
            if DisplayConfigGetDeviceInfo(&mut s.header) != 0 || DisplayConfigGetDeviceInfo(&mut t.header) != 0 { return None }
            let (device, name) = (text(&s.viewGdiDeviceName), text(&t.monitorFriendlyDeviceName));
            let shown = if name.is_empty() { device.trim_start_matches(r"\\.\").to_string() } else { name };
            Some((device, text(&t.monitorDevicePath), shown))
        }).collect()
    }
}

// MARK: The layer behind the icons
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    /// Parent of the background windows.
    parent: HWND,
    /// The icon view, if it has the same parent. Backgrounds go right below it.
    icons: Option<HWND>,
    /// The top-level window that holds the icons.
    pub host: HWND,
}
/// Asks Explorer for the layer it uses to fade between wallpapers, and finds where the icons are now.
/// Up to Windows 11 23H2 that is a separate WorkerW window. Since 24H2, icons and wallpaper are both inside Progman.
pub fn layer() -> Option<Layer> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok()?;
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        for n in 0..10 {
            if let Some(host) = icon_host(progman) {
                let icons = FindWindowExW(Some(host), None, w!("SHELLDLL_DefView"), None).ok();
                let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
                super::note(&format!("icons in {}, raised {raised}", if host == progman { "Progman" } else { "WorkerW" }));
                if host != progman {
                    if let Ok(parent) = FindWindowExW(None, Some(host), w!("WorkerW"), None) {
                        return Some(Layer { parent, icons: None, host });
                    }
                } else if raised || n == 9 {
                    return Some(Layer { parent: progman, icons, host });
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        None
    }
}
/// The list control that shows the icons.
pub fn icon_list() -> Option<HWND> {
    unsafe {
        let host = icon_host(FindWindowW(w!("Progman"), None).ok()?)?;
        let view = FindWindowExW(Some(host), None, w!("SHELLDLL_DefView"), None).ok()?;
        FindWindowExW(Some(view), None, w!("SysListView32"), None).ok()
    }
}
unsafe fn icon_host(progman: HWND) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> BOOL {
        if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok() {
            *(found.0 as *mut HWND) = h;
            return false.into();
        }
        true.into()
    }
    if FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None).is_ok() {
        return Some(progman);
    }
    let mut found = HWND::default();
    let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize));
    (!found.is_invalid()).then_some(found)
}

// MARK: Windows
const DESK: PCWSTR = w!("TunepaperDesk");
const RECORD: PCWSTR = w!("TunepaperRecord");
const PLAIN: PCWSTR = w!("TunepaperWindow");

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}
pub fn register(main: WNDPROC, plain: WNDPROC, record: WNDPROC) {
    unsafe {
        let icon = LoadIconW(Some(instance()), PCWSTR(1 as _)).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        for (name, proc, brush) in [(MAIN, main, 0), (DESK, Some(desk_proc as _), 0), (RECORD, record, GetStockObject(BLACK_BRUSH).0 as isize), (PLAIN, plain, CreateSolidBrush(COLORREF(0x231a14)).0 as isize)] {
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: proc, hInstance: instance(), hIcon: icon, hIconSm: icon, hCursor: cursor, hbrBackground: HBRUSH(brush as _), lpszClassName: name, ..Default::default() });
        }
    }
}
pub unsafe extern "system" fn desk_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // Stay below normal windows, whatever is clicked.
        WM_WINDOWPOSCHANGING if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CHILD.0 == 0 => {
            let p = &mut *(l.0 as *mut WINDOWPOS);
            if GetWindowLongPtrW(h, GWLP_USERDATA) != 0 && !STACKING.load(Ordering::Relaxed) {
                p.flags |= SWP_NOZORDER;
            } else if !p.flags.contains(SWP_NOZORDER) {
                p.hwndInsertAfter = HWND_BOTTOM;
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => LRESULT(0),
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// A window behind the icons. Invisible until `reveal`, so that nothing flashes before the page is drawn.
pub fn background(layer: &Layer, r: Rect) -> windows::core::Result<HWND> {
    unsafe {
        let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, DESK, w!("Tunepaper"), WS_POPUP | WS_CLIPCHILDREN, r.x, r.y, r.w, r.h, None, None, Some(instance()), None)?;
        SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA)?;
        SetWindowLongPtrW(h, GWL_STYLE, (WS_CHILD | WS_CLIPCHILDREN).0 as isize);
        SetParent(h, Some(layer.parent))?;
        place_background(layer, h, r);
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(h)
    }
}
pub fn place_background(layer: &Layer, h: HWND, r: Rect) {
    unsafe {
        let mut p = [POINT { x: r.x, y: r.y }];
        MapWindowPoints(None, Some(layer.parent), &mut p);
        SetWindowPos(h, Some(layer.icons.unwrap_or(HWND_TOP)), p[0].x, p[0].y, r.w, r.h, SWP_NOACTIVATE).ok();
    }
}
pub fn reveal(h: HWND) {
    unsafe { SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).ok() };
}
/// Without this, the last picture can stay on the older kind of desktop.
pub fn repaint(layer: &Layer) {
    if layer.icons.is_none() {
        unsafe { let _ = RedrawWindow(Some(layer.parent), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN); }
    }
}

/// A see-through window above the icons and below normal windows. Its owner is the icon window, so "Show desktop" keeps it visible.
pub fn panel(layer: &Layer, r: Rect, clicks: bool, typing: bool) -> windows::core::Result<HWND> {
    unsafe {
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
        if !typing { ex |= WS_EX_NOACTIVATE }
        if !clicks { ex |= WS_EX_LAYERED | WS_EX_TRANSPARENT }
        let h = CreateWindowExW(ex, DESK, w!("Tunepaper"), WS_POPUP, r.x, r.y, r.w, r.h, Some(layer.host), None, Some(instance()), None)?;
        if !clicks { SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).ok(); }
        // An empty blur region makes Windows respect the page's transparency.
        let region = CreateRectRgn(0, 0, -1, -1);
        DwmEnableBlurBehindWindow(h, &DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: true.into(), hRgnBlur: region, ..Default::default() }).ok();
        let _ = DeleteObject(region.into());
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(h)
    }
}
/// Puts windows at the bottom, the last one lowest.
pub fn stack(hs: impl IntoIterator<Item = HWND>) {
    STACKING.store(true, Ordering::Relaxed);
    for h in hs {
        unsafe { SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).ok() };
    }
    STACKING.store(false, Ordering::Relaxed);
}
static STACKING: AtomicBool = AtomicBool::new(false);
/// The window keeps its place among the others when it is clicked, because it lies over some of them.
pub fn keep_order(h: HWND) {
    unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, 1) };
}
/// A window that takes the mouse but is too faint to see. Hidden at first.
pub fn faint(layer: &Layer) -> windows::core::Result<HWND> {
    unsafe {
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, RECORD, w!("Tunepaper"), WS_POPUP, 0, 0, 1, 1, Some(layer.host), None, Some(instance()), None)?;
        SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA)?;
        Ok(h)
    }
}
pub fn place(h: HWND, r: Rect) {
    unsafe { SetWindowPos(h, None, r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE).ok() };
}
pub fn show(h: HWND, on: bool) {
    unsafe { let _ = ShowWindow(h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
}
pub fn alive(h: HWND) -> bool {
    unsafe { IsWindow(Some(h)).as_bool() }
}
pub fn close(h: HWND) {
    unsafe { DestroyWindow(h).ok() };
}
/// An ordinary window in the middle of the given display.
pub fn plain(title: &str, m: &Display) -> windows::core::Result<HWND> {
    unsafe {
        let px = |v: f64| (v * m.scale) as i32;
        let (w, h) = (px(680.).min(m.work.w), px(620.).min(m.work.h));
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let win = CreateWindowExW(Default::default(), PLAIN, PCWSTR(title.as_ptr()), WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX, m.work.x + (m.work.w - w) / 2, m.work.y + (m.work.h - h) / 2, w, h, None, None, Some(instance()), None)?;
        DwmSetWindowAttribute(win, DWMWA_USE_IMMERSIVE_DARK_MODE, &BOOL(1) as *const _ as _, 4).ok();
        let _ = ShowWindow(win, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(win);
        Ok(win)
    }
}
pub fn inside(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r).ok() };
    (r.right, r.bottom)
}
