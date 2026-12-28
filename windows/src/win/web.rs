//! One web view per window. Pages are built into the program, and nothing else can be opened in them.
use super::{post, store, Event};
use crate::pages;
use serde_json::Value;
use webview2_com::{take_pwstr, CoreWebView2EnvironmentOptions, Microsoft::Web::WebView2::Win32::*, *};
use windows::{core::{w, Interface, Result, HSTRING, PWSTR}, Win32::{Foundation::{E_FAIL, HWND, RECT}, UI::Shell::SHCreateMemStream}};

pub struct View {
    pub hwnd: HWND,
    pub scale: f64,
    pub size: (i32, i32),
    controller: Option<ICoreWebView2Controller>,
    web: Option<ICoreWebView2>,
}
impl View {
    pub fn new(hwnd: HWND, scale: f64, size: (i32, i32)) -> View {
        View { hwnd, scale, size, controller: None, web: None }
    }
    pub fn attach(&mut self, c: ICoreWebView2Controller) {
        self.web = unsafe { c.CoreWebView2().ok() };
        self.controller = Some(c);
        self.resize(self.size, self.scale);
    }
    pub fn resize(&mut self, size: (i32, i32), scale: f64) {
        (self.size, self.scale) = (size, scale);
        if let Some(c) = &self.controller {
            unsafe {
                // Follow the display's scale only. The text size setting would break the layout.
                if let Ok(c) = c.cast::<ICoreWebView2Controller3>() { c.SetRasterizationScale(scale).ok(); }
                c.SetBounds(RECT { left: 0, top: 0, right: size.0, bottom: size.1 }).ok();
            }
        }
    }
    pub fn show(&self, on: bool) {
        if let Some(c) = &self.controller { unsafe { c.SetIsVisible(on).ok() }; }
    }
    pub fn focus(&self) {
        if let Some(c) = &self.controller { unsafe { c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC).ok() }; }
    }
    pub fn send(&self, m: &Value) {
        if let Some(w) = &self.web { unsafe { w.PostWebMessageAsJson(&HSTRING::from(m.to_string())).ok() }; }
    }
    pub fn reload(&self) {
        if let Some(w) = &self.web { unsafe { w.Reload().ok() }; }
    }
    pub fn close(&self) {
        if let Some(c) = &self.controller { unsafe { c.Close().ok() }; }
        super::desktop::close(self.hwnd);
    }
}

pub fn environment(done: impl FnOnce(Result<ICoreWebView2Environment>) + 'static) -> Result<()> {
    let options = CoreWebView2EnvironmentOptions::default();
    // The views are always partly covered. Without this, the browser may stop drawing them.
    unsafe { options.set_additional_browser_arguments("--disable-features=CalculateNativeWinOcclusion,msWebOOUI,msPdfOOUI --disable-background-networking".into()) };
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
        done(r.and_then(|_| env.ok_or(E_FAIL.into())));
        Ok(())
    }));
    let options: ICoreWebView2EnvironmentOptions = options.into();
    unsafe { CreateCoreWebView2EnvironmentWithOptions(None, &HSTRING::from(store::cache_folder().as_os_str()), &options, &handler) }
}

/// Starts a web view in the window. `done` gets it once it is ready to show.
pub fn create(env: &ICoreWebView2Environment, hwnd: HWND, id: u32, page: &'static str, script: String, done: impl FnOnce(Result<ICoreWebView2Controller>) + 'static) -> Result<()> {
    let e = env.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
        done(r.and_then(|_| c.ok_or(E_FAIL.into())).and_then(|c| unsafe { setup(&e, &c, id, page, &script).map(|_| c) }));
        Ok(())
    }));
    unsafe { env.CreateCoreWebView2Controller(hwnd, &handler) }
}
unsafe fn setup(env: &ICoreWebView2Environment, c: &ICoreWebView2Controller, id: u32, page: &str, script: &str) -> Result<()> {
    let web = c.CoreWebView2()?;
    c.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
    if let Ok(c) = c.cast::<ICoreWebView2Controller3>() {
        c.SetShouldDetectMonitorScaleChanges(false).ok();
    }
    if let Ok(c) = c.cast::<ICoreWebView2Controller4>() {
        c.SetAllowExternalDrop(false).ok();
    }
    let s = web.Settings()?;
    s.SetAreDefaultContextMenusEnabled(false)?;
    s.SetAreDevToolsEnabled(false)?;
    s.SetIsStatusBarEnabled(false)?;
    s.SetIsZoomControlEnabled(false)?;
    if let Ok(s) = s.cast::<ICoreWebView2Settings3>() {
        s.SetAreBrowserAcceleratorKeysEnabled(false)?; // no reload or find; copy and paste still work
    }

    let mut token = 0;
    web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
        if let Some(a) = a {
            let mut s = PWSTR::null();
            a.WebMessageAsJson(&mut s)?;
            if let Ok(v) = serde_json::from_str(&take_pwstr(s)) {
                post(Event::Page(id, v));
            }
        }
        Ok(())
    })), &mut token)?;
    web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(|_, a| {
        if let Some(a) = a {
            let mut s = PWSTR::null();
            a.Uri(&mut s)?;
            if !take_pwstr(s).starts_with(pages::ORIGIN) { a.SetCancel(true)?; }
        }
        Ok(())
    })), &mut token)?;
    web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| {
        if let Some(a) = a { a.SetHandled(true)?; }
        Ok(())
    })), &mut token)?;
    web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| {
        if let Some(a) = a {
            let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            a.ProcessFailedKind(&mut k)?;
            if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                post(Event::Restart);
            } else if k == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                post(Event::Reload(id));
            }
        }
        Ok(())
    })), &mut token)?;

    web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    let env = env.clone();
    web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        let mut s = PWSTR::null();
        a.Request()?.Uri(&mut s)?;
        let uri = take_pwstr(s);
        if uri.starts_with("data:") { return Ok(()) }
        let r = match uri.strip_prefix(pages::ORIGIN).and_then(pages::load) {
            Some((bytes, kind)) => env.CreateWebResourceResponse(SHCreateMemStream(Some(&bytes)).as_ref(), 200, w!("OK"), &HSTRING::from(format!("Content-Type: {kind}\r\nCache-Control: max-age=3600")))?,
            None => env.CreateWebResourceResponse(None, 404, w!("Not Found"), w!(""))?,
        };
        a.SetResponse(&r)
    })), &mut token)?;
    // The script has to be registered before the page loads.
    let (w2, url) = (web.clone(), HSTRING::from(format!("{}{page}.html", pages::ORIGIN)));
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| w2.Navigate(&url)));
    web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &done)?;
    Ok(())
}
