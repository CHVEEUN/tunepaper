//! Starts a playlist in the Spotify app. Its address only opens the page, and there is no official way for another Windows program to start it,
//! so this presses the page's play button through UI Automation, the same way a screen reader does.
use super::{note, open, post, Event};
use std::{sync::atomic::{AtomicU32, Ordering}, thread::sleep, time::{Duration, Instant}};
use windows::{core::{Result, BOOL, PWSTR}, Win32::{Foundation::*, System::{Com::*, Threading::*}, UI::{Accessibility::*, WindowsAndMessaging::*}}};

static TURN: AtomicU32 = AtomicU32::new(0);
/// How long Spotify may take to start and to show the page.
const WAIT: Duration = Duration::from_secs(20);
const LANDMARK_MAIN: i32 = 80002;

pub fn start(url: String, name: String, view: u32) {
    let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        let shown = window().is_some_and(|h| unsafe { !IsIconic(h).as_bool() });
        open(&url);
        let r = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().and_then(|_| press(&name, turn)) };
        note(&format!("playlist: {r:?}"));
        if TURN.load(Ordering::Relaxed) != turn { return }
        // Puts the window away again if it was not on the screen before.
        if let (Ok(true), false, Some(h)) = (&r, shown, window()) { unsafe { let _ = ShowWindowAsync(h, SW_MINIMIZE); } }
        post(Event::ListStarted(view));
    });
}
/// True once the page's button has turned into a pause button.
unsafe fn press(name: &str, turn: u32) -> Result<bool> {
    let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?;
    let buttons = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into())?;
    let main = ui.CreatePropertyCondition(UIA_LandmarkTypePropertyId, &LANDMARK_MAIN.into())?;
    let (from, mut since, mut pressed, mut tries, mut seen) = (Instant::now(), None::<Instant>, None::<Instant>, 0, 0);
    while from.elapsed() < WAIT && TURN.load(Ordering::Relaxed) == turn {
        sleep(Duration::from_millis(300));
        let Some(root) = window().and_then(|h| ui.ElementFromHandle(h).ok()) else { continue };
        // The part with the page. The list on the left and the player at the bottom have play buttons too.
        let Ok(page) = root.FindFirst(TreeScope_Descendants, &main) else { continue };
        let Ok(all) = page.FindAll(TreeScope_Descendants, &buttons) else { continue };
        let list: Vec<_> = (0..all.Length()?).filter_map(|i| { let e = all.GetElement(i).ok()?; let n = e.CurrentName().ok()?.to_string(); Some((e, n)) }).collect();
        if list.len() != seen {
            seen = list.len();
            note(&format!("playlist: {seen} buttons"));
        }
        if seen == 0 { continue }
        // The page before it can still be there for a moment, so wait for the name. A list that was renamed here never shows it.
        let named = |n: &str| n.to_lowercase().contains(&name.to_lowercase());
        let late = since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(4);
        let Some((e, kind)) = list.iter().filter_map(|(e, n)| Some((e, n, kind(n)?))).find(|(_, n, _)| named(n) || late || pressed.is_some()).map(|(e, _, k)| (e, k)) else { continue };
        if kind == Button::Pause { return Ok(true) }
        if pressed.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { continue }
        if tries == 4 { return Ok(false) }
        // While Spotify is starting, the button is there but does nothing yet.
        if !e.CurrentIsEnabled()?.as_bool() { continue }
        // Every second try uses the older of the two ways.
        let r = if tries % 2 == 0 { e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke()) }
            else { e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).and_then(|p| p.DoDefaultAction()) };
        note(&format!("playlist: pressed {:?}", r.as_ref().err()));
        if r.is_err_and(|e| e.code().0 as u32 == UIA_E_ELEMENTNOTENABLED) { continue }
        tries += 1;
        pressed = Some(Instant::now());
    }
    Ok(false)
}
#[derive(PartialEq)]
enum Button {
    Play,
    Pause,
}
/// By its label, in Spotify's Korean or English.
fn kind(label: &str) -> Option<Button> {
    let l = label.trim().to_lowercase();
    if l.starts_with("pause") || l.contains("일시정지") || l.contains("일시 정지") || l.contains("일시중지") || l.contains("일시 중지") { return Some(Button::Pause) }
    (l == "play" || l.starts_with("play ") || l.ends_with("재생") || l.ends_with("재생하기")).then_some(Button::Play).filter(|_| !l.contains("셔플"))
}
/// Spotify's main window, if it has one.
fn window() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let (mut class, mut pid) = ([0u16; 32], 0);
        let n = GetClassNameW(h, &mut class) as usize;
        if !IsWindowVisible(h).as_bool() || !String::from_utf16_lossy(&class[..n]).starts_with("Chrome_WidgetWin") || GetWindowTextLengthW(h) == 0 { return true.into() }
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true.into() };
        let (mut path, mut len) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len).is_ok();
        CloseHandle(p).ok();
        if !ok || !String::from_utf16_lossy(&path[..len as usize]).to_lowercase().ends_with("\\spotify.exe") { return true.into() }
        *(l.0 as *mut Option<HWND>) = Some(h);
        false.into()
    }
    let mut found = None;
    unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut Option<HWND> as isize)).ok() };
    found
}
