//! Finds where the desktop icons are, so that the cards can stay clear of them.
use super::{desktop, note, post, Event};
use crate::layout::Rect;
use std::cell::Cell;
use windows::{core::{Error, Interface, Result}, Win32::{Foundation::*, Graphics::Gdi::ClientToScreen, System::{Com::*, Variant::VARIANT}, UI::{Shell::*, WindowsAndMessaging::*}}};

/// Runs on its own thread, because Explorer can be slow to answer.
pub fn start() {
    std::thread::spawn(|| unsafe {
        // The desktop view's interfaces expect a single-threaded apartment, which has to answer messages while it waits.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        SetTimer(None, 0, 5000, None);
        let mut m = MSG::default();
        let (mut last, mut failed) = (None, false);
        loop {
            match read() {
                Ok(l) => {
                    failed = false;
                    if last.as_ref() != Some(&l) {
                        last = Some(l.clone());
                        post(Event::Icons(l));
                    }
                }
                Err(e) => if !std::mem::replace(&mut failed, true) { note(&format!("icons, {}: {e}", STEP.get())) },
            }
            while GetMessageW(&mut m, None, 0, 0).as_bool() && m.message != WM_TIMER { DispatchMessageW(&m); }
        }
    });
}
thread_local!(static STEP: Cell<&'static str> = const { Cell::new("") });
fn at(step: &'static str) -> impl Fn(&Error) {
    move |_| STEP.set(step)
}
/// The cell of each icon in screen pixels. Empty when the icons are hidden.
unsafe fn read() -> Result<Vec<Rect>> {
    // Asking the view for its window fails from another process, so find it by class.
    let list = desktop::icon_list().ok_or(E_FAIL)?;
    if !IsWindowVisible(list).as_bool() { return Ok(vec![]) }
    let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).inspect_err(at("windows"))?;
    let (mut h, none) = (0, VARIANT::default());
    let desktop = shell.FindWindowSW(&none, &none, SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH).inspect_err(at("desktop"))?;
    let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser).inspect_err(at("browser"))?;
    let shown = browser.QueryActiveShellView().inspect_err(at("view"))?;
    let view: IFolderView2 = shown.cast().inspect_err(at("folder"))?;
    let (mut mode, mut size, mut cell, mut zero) = (Default::default(), 0, POINT::default(), POINT::default());
    view.GetViewModeAndIconSize(&mut mode, &mut size).inspect_err(at("size"))?;
    view.GetSpacing(&mut cell).inspect_err(at("spacing"))?;
    let _ = ClientToScreen(list, &mut zero);
    // The position is that of the picture, which is in the middle of the cell. The name can be as wide as the cell.
    let side = ((cell.x - size) / 2).max(0);
    (0..view.ItemCount(SVGIO_ALLVIEW).inspect_err(at("count"))?).map(|i| {
        let item = view.Item(i)?;
        let p = view.GetItemPosition(item);
        CoTaskMemFree(Some(item as _));
        p.map(|p| Rect { x: zero.x + p.x - side, y: zero.y + p.y, w: cell.x, h: cell.y })
    }).collect()
}
