//! Full-engine tabs: the WebView2 runtime (Chromium, shipped with windows) hosted in the
//! content area, for sites that need javascript, video calls or a camera. It starts on
//! first use, so reading with the light engine never pays for it. Callbacks only queue
//! events; the window thread handles them on its next message, never inside a call.

use std::cell::{Cell, RefCell};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_RMENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_FULL: u32 = WM_APP + 1;

/// Flags for the full engine's chromium, each measured on a youtube video page (631 mb with
/// none): no gpu process (the intel driver alone is 300 mb; video decodes on the cpu), no
/// spare renderer, the network, audio and storage services inside the browser process, and
/// v8's memory-saving mode (renderer 301 -> 190 mb, slower heavy javascript). Together: 298 mb.
/// HAYATE_CHROMIUM_ARGS overrides them.
pub const CHROMIUM_ARGS: &str = "--disable-gpu --disable-features=SpareRendererForSitePerProcess,BackForwardCache,Translate,OptimizationHints,MediaRouter,AudioServiceOutOfProcess,StorageServiceOutOfProcess,msSmartScreenProtection,msEdgeTranslate --enable-features=NetworkServiceInProcess2 --disable-background-networking --disable-component-update --renderer-process-limit=2 --js-flags=--optimize-for-size,--lite-mode";

pub enum Ev {
    Env(std::result::Result<ICoreWebView2Environment, String>),
    Ready { tab: u64, ctl: ICoreWebView2Controller },
    Failed { tab: u64, err: String },
    Url { tab: u64, url: String },
    Title { tab: u64, title: String },
    Loading { tab: u64, on: bool },
    /// a page asked for a new window: the address, and the site that asked ("extension"
    /// for an extension's page). Never empty, which would mean you asked
    NewWindow { url: String, from: String },
    Key { vk: u32, alt: bool },
    /// the page got the keyboard, by a click most of the time
    Focus { tab: u64 },
    /// a jpeg of what the tab shows, kept for when it is parked
    Picture { tab: u64, jpeg: Vec<u8> },
    /// a png of the page that was asked for, or None when Chromium could not make one
    Shot { png: Option<Vec<u8>>, whole: bool },
    /// the blocker stopped a request
    Blocked { tab: u64 },
    /// the page started or stopped making sound
    Sound { tab: u64, on: bool },
    /// Chromium took an extension's folder, or would not: (its id, its name)
    ExtAdded { dir: String, result: std::result::Result<(String, String), String> },
    /// the extensions Chromium has; None when it could not say
    ExtList(Option<Vec<ExtInfo>>),
    /// the sites Chromium keeps cookies for, and how many
    CookieSites(Vec<(String, usize)>),
    /// a navigation to a malware or phishing site was stopped
    Danger { tab: u64, url: String },
}

thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
    static MAIN: Cell<isize> = const { Cell::new(0) };
}

fn push(e: Ev) {
    EVENTS.with(|q| q.borrow_mut().push(e));
    let h = MAIN.with(|m| m.get());
    unsafe {
        let _ = PostMessageW(Some(HWND(h as *mut _)), WM_FULL, WPARAM(0), LPARAM(0));
    }
}

pub fn take() -> Vec<Ev> {
    EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

const LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));

fn data_dir() -> std::path::PathBuf {
    crate::profile::local()
}

/// Puts the small WebView2 loader where windows finds it, once.
fn ensure_loader() -> std::result::Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join("WebView2Loader.dll");
    if !LOADER.is_empty() && std::fs::metadata(&p).ok().map(|m| m.len() as usize) != Some(LOADER.len()) {
        std::fs::write(&p, LOADER).map_err(|e| format!("writing the webview2 loader: {e}"))?;
    }
    let target = if LOADER.is_empty() { std::path::PathBuf::from("WebView2Loader.dll") } else { p };
    unsafe { LoadLibraryW(&HSTRING::from(target.as_os_str())).map_err(|e| format!("webview2 loader: {e}"))? };
    Ok(())
}

/// Starts the shared environment (one browser process for every full tab).
pub fn start(hwnd: HWND) -> std::result::Result<(), String> {
    MAIN.with(|m| m.set(hwnd.0 as isize));
    ensure_loader()?;
    let data = HSTRING::from(data_dir().join("webview2").as_os_str());
    let opts = CoreWebView2EnvironmentOptions::default();
    let args = std::env::var("HAYATE_CHROMIUM_ARGS").unwrap_or_else(|_| CHROMIUM_ARGS.to_string());
    unsafe {
        opts.set_additional_browser_arguments(args);
        // with none added this costs nothing; it has to be on from the start for one to
        // be added later
        opts.set_are_browser_extensions_enabled(true);
    }
    let options: ICoreWebView2EnvironmentOptions = opts.into();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|r, env| {
        push(Ev::Env(match (r, env) {
            (Ok(()), Some(e)) => Ok(e),
            (Err(e), _) => Err(e.message().to_string()),
            _ => Err("no environment".into()),
        }));
        Ok(())
    }));
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), PCWSTR(data.as_ptr()), &options, &handler) }.map_err(|e| format!("webview2: {}", e.message()))
}

pub fn create(env: &ICoreWebView2Environment, hwnd: HWND, tab: u64) -> std::result::Result<(), String> {
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, ctl| {
        match (r, ctl) {
            (Ok(()), Some(c)) => push(Ev::Ready { tab, ctl: c }),
            (Err(e), _) => push(Ev::Failed { tab, err: e.message().to_string() }),
            _ => push(Ev::Failed { tab, err: "no controller".into() }),
        }
        Ok(())
    }));
    unsafe { env.CreateCoreWebView2Controller(hwnd, &handler) }.map_err(|e| e.message().to_string())
}

fn source(wv: &ICoreWebView2) -> String {
    let mut p = PWSTR::null();
    unsafe {
        if wv.Source(&mut p).is_ok() {
            return take_pwstr(p);
        }
    }
    String::new()
}

/// Hooks a new view's events to its tab.
/// Strips the ad data out of youtube's player responses before the player reads them
/// (what uBlock Origin's json-prune scriptlet does).
const YT_SCRIPT: &str = r#"(()=>{if(!/(^|\.)youtube\.com$/.test(location.hostname))return;const K=['adPlacements','playerAds','adSlots','adBreakHeartbeatParams'];const P=o=>{try{if(o&&typeof o==='object'){for(const k of K)if(k in o)delete o[k];if(o.playerResponse)P(o.playerResponse);}}catch(e){}return o};const jp=JSON.parse;JSON.parse=function(){return P(jp.apply(this,arguments))};const rj=Response.prototype.json;Response.prototype.json=function(){return rj.apply(this,arguments).then(P)};let v;try{Object.defineProperty(window,'ytInitialPlayerResponse',{configurable:true,get(){return v},set(x){v=P(x)}})}catch(e){}})();"#;

fn host_of(url: &str) -> String {
    let r = url.split("://").nth(1).unwrap_or(url);
    r.split(['/', '?', '#', ':']).next().unwrap_or("").to_ascii_lowercase()
}

/// The site a new window was asked for by. A page with no site of its own, or one that
/// claims ours, is a stranger.
fn opener_site(url: &str) -> String {
    let host = host_of(url);
    if url.starts_with("chrome-extension://") {
        "extension".into()
    } else if host.is_empty() || host == crate::web::load::OWN || !url.starts_with("http") {
        "invalid.invalid".into()
    } else {
        host
    }
}

fn kind_of(c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> crate::web::block::Kind {
    use crate::web::block::Kind;
    match c {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => Kind::Document,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => Kind::Stylesheet,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => Kind::Image,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => Kind::Media,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => Kind::Font,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => Kind::Script,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => Kind::Xhr,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => Kind::Websocket,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => Kind::Ping,
        _ => Kind::Other,
    }
}

pub fn wire(ctl: &ICoreWebView2Controller, tab: u64, env: Option<ICoreWebView2Environment>) -> windows::core::Result<ICoreWebView2> {
    let wv = unsafe { ctl.CoreWebView2()? };
    let mut tok = 0i64;
    unsafe {
        // Chromium offers to save a sign-in and fills it next time, in its own profile
        if let Ok(s4) = wv.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            let on = super::prefs::get().passwords;
            let _ = s4.SetIsPasswordAutosaveEnabled(on);
            let _ = s4.SetIsGeneralAutofillEnabled(on);
        }
        // the blocker sees every request before it leaves
        wv.AddWebResourceRequestedFilter(windows::core::w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        wv.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |w, args| {
                let (Some(w), Some(a), Some(env)) = (w, args, env.as_ref()) else { return Ok(()) };
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                a.ResourceContext(&mut ctx)?;
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    return Ok(());
                }
                let page = host_of(&source(&w));
                let Some(b) = crate::web::block::get_for(&page) else { return Ok(()) };
                let mut p = PWSTR::null();
                a.Request()?.Uri(&mut p)?;
                let url = take_pwstr(p);
                if b.blocks(&url, &page, kind_of(ctx)) {
                    let resp = env.CreateWebResourceResponse(None, 403, windows::core::w!("Blocked"), windows::core::w!(""))?;
                    a.SetResponse(&resp)?;
                    push(Ev::Blocked { tab });
                }
                Ok(())
            })),
            &mut tok,
        )?;
        // each page's own hiding rules go in as its content starts to load
        wv.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |w, _| {
                let Some(w) = w else { return Ok(()) };
                let host = host_of(&source(&w));
                let mut css = crate::web::hide::css(&host);
                if let Some(b) = crate::web::block::get_for(&host) {
                    css.push_str(&b.site_hiding(&host));
                }
                if !css.is_empty() {
                    let js = format!("(()=>{{const s=document.createElement('style');s.textContent={};(document.head||document.documentElement).appendChild(s)}})()", json_str(&css));
                    let _ = w.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))));
                }
                Ok(())
            })),
            &mut tok,
        )?;
        if crate::web::block::get().is_some() {
            let _ = wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(YT_SCRIPT), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))));
        }
        wv.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    push(Ev::Url { tab, url: source(&w) });
                }
                Ok(())
            })),
            &mut tok,
        )?;
        if let Ok(w8) = wv.cast::<ICoreWebView2_8>() {
            w8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                    let mut on = BOOL::default();
                    if let Some(w8) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                        let _ = w8.IsDocumentPlayingAudio(&mut on);
                    }
                    push(Ev::Sound { tab, on: on.as_bool() });
                    Ok(())
                })),
                &mut tok,
            )?;
        }
        wv.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let mut p = PWSTR::null();
                    if w.DocumentTitle(&mut p).is_ok() {
                        push(Ev::Title { tab, title: take_pwstr(p) });
                    }
                }
                Ok(())
            })),
            &mut tok,
        )?;
        wv.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(a) = args {
                    let mut p = PWSTR::null();
                    if a.Uri(&mut p).is_ok() {
                        let url = take_pwstr(p);
                        if crate::web::block::is_danger(&url) {
                            a.SetCancel(true)?;
                            push(Ev::Danger { tab, url });
                            return Ok(());
                        }
                    }
                }
                push(Ev::Loading { tab, on: true });
                Ok(())
            })),
            &mut tok,
        )?;
        wv.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                push(Ev::Loading { tab, on: false });
                Ok(())
            })),
            &mut tok,
        )?;
        wv.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |w, args| {
                if let Some(a) = args {
                    let opener = w.map(|w| source(&w)).unwrap_or_default();
                    let mut p = PWSTR::null();
                    if a.Uri(&mut p).is_ok() {
                        let url = take_pwstr(p);
                        let _ = a.SetHandled(true);
                        push(Ev::NewWindow { url, from: opener_site(&opener) });
                    }
                }
                Ok(())
            })),
            &mut tok,
        )?;
        ctl.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                push(Ev::Focus { tab });
                Ok(())
            })),
            &mut tok,
        )?;
        // the browser's own shortcuts still work while the page has the keyboard
        ctl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                let mut vk = 0u32;
                a.KeyEventKind(&mut kind)?;
                a.VirtualKey(&mut vk)?;
                let alt = kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && !alt {
                    return Ok(());
                }
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                // Ctrl+Alt comes as an ordinary key down, and right Alt types letters
                let alt = alt || GetKeyState(VK_MENU.0 as i32) < 0;
                let altgr = ctrl && GetKeyState(VK_RMENU.0 as i32) < 0;
                if !altgr && ours(vk, ctrl, shift, alt) {
                    a.SetHandled(true)?;
                    push(Ev::Key { vk, alt });
                }
                Ok(())
            })),
            &mut tok,
        )?;
    }
    Ok(wv)
}

/// Whether a key pressed in a Chromium page is one of the browser's own. The rest stay
/// with the page, which has its own uses for many of them: Ctrl+F finds in Chromium,
/// Ctrl+S, Ctrl+D, Ctrl+Z and the rest of the plain ones belong to web apps.
fn ours(vk: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
    let key = |keys: &[u8]| vk < 256 && keys.contains(&(vk as u8));
    let digit = (0x31..=0x39).contains(&vk);
    match (ctrl, alt) {
        // side by side, the passwords kept, a picture of the whole page, and from one
        // page of a pair to the other
        (true, true) => key(b"NLX") || matches!(vk, 0x25 | 0x27),
        // back, forward, the address, a space, and closing the window
        (false, true) => digit || key(b"D") || matches!(vk, 0x25 | 0x27 | 0x73),
        // engine, hide, what is hidden, float the video, tabs on top, reopen, bookmarks,
        // copy and paste an address, a picture, and the tab before and after
        (true, false) if shift => key(b"EHUPSTOCVX") || digit || matches!(vk, 0x09 | 0xDB | 0xDD),
        // address, tabs, mute, history, downloads, settings, zoom
        (true, false) => key(b"LKTWMHJ") || digit || matches!(vk, 0x09 | 0x21 | 0x22 | 0xBC),
        (false, false) => matches!(vk, 0x74 | 0x75),
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => {}
            c if (c as u32) < 0x20 => {}
            '<' => o.push_str("\\u003c"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub fn place(ctl: &ICoreWebView2Controller, r: RECT, visible: bool) {
    unsafe {
        let _ = ctl.SetBounds(r);
        let _ = ctl.SetIsVisible(visible);
        if let Ok(wv) = ctl.CoreWebView2() {
            if let Ok(w19) = wv.cast::<ICoreWebView2_19>() {
                let _ = w19.SetMemoryUsageTargetLevel(if visible { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW });
            }
            let mut sound = BOOL(0);
            if let Ok(w8) = wv.cast::<ICoreWebView2_8>() {
                let _ = w8.IsDocumentPlayingAudio(&mut sound);
            }
            // one you can hear goes on playing
            if !visible && !sound.as_bool() && let Ok(w3) = wv.cast::<ICoreWebView2_3>() {
                // a hidden tab stops running scripts and timers until shown again
                let _ = w3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
            }
        }
    }
}

/// A number in the json object called `name`: what `"name":{..."key":12.5` says.
fn json_number(json: &str, name: &str, key: &str) -> Option<f64> {
    let object = json.split_once(&format!("\"{name}\":{{"))?.1.split('}').next()?;
    object.split_once(&format!("\"{key}\":"))?.1.split(',').next()?.trim().parse().ok()
}

/// Gives Chromium the light engine's cookies for the site `url` is on, before it goes
/// there. They are marked so the page's scripts cannot read them, since the light
/// engine never noted whether the site wanted that, and as sent only over https, since
/// the light engine only fetches https.
pub fn give_cookies(wv: &ICoreWebView2, url: &str) {
    let given = crate::net::cookies::of_site(&host_of(url));
    if given.is_empty() {
        return;
    }
    let Ok(m) = (unsafe { wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) }) else { return };
    for g in given {
        unsafe {
            let Ok(c) = m.CreateCookie(&HSTRING::from(&g.name), &HSTRING::from(&g.value), &HSTRING::from(&g.domain), &HSTRING::from(&g.path)) else { continue };
            if g.until > 0 {
                let _ = c.SetExpires(g.until as f64);
            }
            let _ = c.SetIsSecure(true);
            let _ = c.SetIsHttpOnly(true);
            let _ = c.SetSameSite(match g.same {
                0 => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
                2 => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
                _ => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
            });
            let _ = m.AddOrUpdateCookie(&c);
        }
    }
}

/// Asks for a png of the page, the part that shows or all of it; it arrives as Ev::Shot.
/// Chromium draws the whole page in one go, so a very long one is cut at 12,000 px.
pub fn picture(wv: &ICoreWebView2, whole: bool) {
    let view = wv.clone();
    let take = move |params: String| {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, json| {
            let data = json.split_once("\"data\":\"").and_then(|x| x.1.split('"').next()).unwrap_or("");
            let png = r.ok().and_then(|_| crate::web::load::base64(data)).filter(|p| !p.is_empty());
            push(Ev::Shot { png, whole });
            Ok(())
        }));
        unsafe { view.CallDevToolsProtocolMethod(windows::core::w!("Page.captureScreenshot"), &HSTRING::from(params), &done) }
    };
    let asked = if whole {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
            let side = |k: &str, most: f64| json_number(&json, "cssContentSize", k).filter(|n| *n >= 1.0).map(|n| n.min(most));
            let asked = match (side("width", 4_000.0), side("height", 12_000.0)) {
                (Some(w), Some(h)) => take(format!("{{\"format\":\"png\",\"captureBeyondViewport\":true,\"clip\":{{\"x\":0,\"y\":0,\"width\":{w},\"height\":{h},\"scale\":1}}}}")),
                _ => take("{\"format\":\"png\"}".into()),
            };
            if asked.is_err() {
                push(Ev::Shot { png: None, whole });
            }
            Ok(())
        }));
        unsafe { wv.CallDevToolsProtocolMethod(windows::core::w!("Page.getLayoutMetrics"), windows::core::w!("{}"), &done) }
    } else {
        take("{\"format\":\"png\"}".into())
    };
    if asked.is_err() {
        push(Ev::Shot { png: None, whole });
    }
}

/// The window a view is drawn in: the child of ours that sits where the view was put.
pub fn window_of(ctl: &ICoreWebView2Controller, parent: HWND) -> Option<HWND> {
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GetWindowRect, IsWindowVisible, GW_CHILD, GW_HWNDNEXT};
    unsafe {
        let mut b = RECT::default();
        ctl.Bounds(&mut b).ok()?;
        let mut h = GetWindow(parent, GW_CHILD).ok();
        while let Some(c) = h.filter(|c| !c.is_invalid()) {
            let mut r = RECT::default();
            let _ = GetWindowRect(c, &mut r);
            let mut at = windows::Win32::Foundation::POINT { x: r.left, y: r.top };
            let _ = ScreenToClient(parent, &mut at);
            if IsWindowVisible(c).as_bool() && at.x == b.left && at.y == b.top && r.right - r.left == b.right - b.left {
                return Some(c);
            }
            h = GetWindow(c, GW_HWNDNEXT).ok();
        }
        None
    }
}

/// Asks for a jpeg of the view; it arrives as Ev::Picture.
pub fn capture(wv: &ICoreWebView2, tab: u64) {
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_CUR, STREAM_SEEK_SET};
    unsafe {
        let Ok(stream) = CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true) else { return };
        let s2: IStream = stream.clone();
        let h = CapturePreviewCompletedHandler::create(Box::new(move |r| {
            if r.is_ok() {
                let mut len = 0u64;
                if s2.Seek(0, STREAM_SEEK_CUR, Some(&mut len)).is_ok() && len > 0 && len < 16 << 20 {
                    let _ = s2.Seek(0, STREAM_SEEK_SET, None);
                    let mut buf = vec![0u8; len as usize];
                    let mut got = 0u32;
                    if s2.Read(buf.as_mut_ptr() as *mut _, len as u32, Some(&mut got)).is_ok() {
                        buf.truncate(got as usize);
                        push(Ev::Picture { tab, jpeg: buf });
                    }
                }
            }
            Ok(())
        }));
        let _ = wv.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &stream, &h);
    }
}

pub fn navigate(wv: &ICoreWebView2, url: &str) {
    unsafe {
        let _ = wv.Navigate(&HSTRING::from(url));
    }
}

pub fn can(wv: &ICoreWebView2) -> (bool, bool) {
    let (mut b, mut f) = (BOOL(0), BOOL(0));
    unsafe {
        let _ = wv.CanGoBack(&mut b);
        let _ = wv.CanGoForward(&mut f);
    }
    (b.as_bool(), f.as_bool())
}

/// Turns a page's sound off or on.
pub fn mute(wv: &ICoreWebView2, on: bool) {
    if let Ok(w8) = wv.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8>() {
        unsafe {
            let _ = w8.SetIsMuted(on);
        }
    }
}

/// Lifts the page's video into a picture-in-picture window, which stays above every
/// other. It goes through the DevTools protocol because a page only grants that to a
/// script run as if the person had clicked, and ExecuteScript is not one.
pub fn float_video(wv: &ICoreWebView2) {
    const JS: &str = "(()=>{const v=[...document.querySelectorAll('video')].filter(v=>v.readyState>0);if(!v.length)return;if(document.pictureInPictureElement){document.exitPictureInPicture();return}const p=v.find(v=>!v.paused)||v.sort((a,b)=>b.clientWidth*b.clientHeight-a.clientWidth*a.clientHeight)[0];p.disablePictureInPicture=false;p.requestPictureInPicture()})()";
    as_if_clicked(wv, JS);
}

/// Runs script in the page as if the person had just clicked, which some calls need.
pub fn as_if_clicked(wv: &ICoreWebView2, js: &str) {
    let params = format!("{{\"expression\":{},\"userGesture\":true}}", json_str(js));
    unsafe {
        let _ = wv.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(params), &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))));
    }
}

/// Work for Chromium's list of extensions, done one after another in the hidden view.
#[derive(Clone, Debug, PartialEq)]
pub enum ExtJob {
    /// a folder with an unpacked extension in it
    Add(String),
    Remove(String),
    Enable(String, bool),
    List,
    /// forget what Chromium keeps of these kinds (COREWEBVIEW2_BROWSING_DATA_KINDS)
    Clear(i32),
    /// list the sites Chromium keeps cookies for
    Cookies,
    /// forget everything Chromium keeps for one site: cookies, storage, caches
    ForgetSite(String),
}

#[derive(Clone, Debug)]
pub struct ExtInfo {
    pub id: String,
    pub name: String,
    pub on: bool,
}

fn profile7(ctl: &ICoreWebView2Controller) -> Option<ICoreWebView2Profile7> {
    unsafe { ctl.CoreWebView2().ok()?.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast().ok() }
}

fn ext_info(e: &ICoreWebView2BrowserExtension) -> ExtInfo {
    let (mut id, mut name, mut on) = (PWSTR::null(), PWSTR::null(), BOOL::default());
    unsafe {
        let _ = e.Id(&mut id);
        let _ = e.Name(&mut name);
        let _ = e.IsEnabled(&mut on);
    }
    ExtInfo { id: take_pwstr(id), name: take_pwstr(name), on: on.as_bool() }
}

fn ext_list(l: Option<ICoreWebView2BrowserExtensionList>) -> Vec<ICoreWebView2BrowserExtension> {
    let Some(l) = l else { return Vec::new() };
    let mut n = 0u32;
    unsafe {
        let _ = l.Count(&mut n);
        (0..n).filter_map(|i| l.GetValueAtIndex(i).ok()).collect()
    }
}

/// Runs the jobs in order: each starts when the one before has finished, so the list
/// asked for last shows what the others did.
pub fn extension_jobs(ctl: &ICoreWebView2Controller, jobs: Vec<ExtJob>) {
    match (profile7(ctl), unsafe { ctl.CoreWebView2() }) {
        (Some(p), Ok(wv)) => run_ext(p, wv, jobs),
        _ => push(Ev::ExtList(None)),
    }
}

/// Sites that keep IndexedDB in Chromium's profile, read from its folder names
/// ("https_bsky.app_0.indexeddb.leveldb"): many apps keep all they have there and set
/// no cookie at all.
pub fn storage_sites() -> Vec<String> {
    let dir = data_dir().join("webview2").join("EBWebView").join("Default").join("IndexedDB");
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let rest = n.strip_prefix("https_").or_else(|| n.strip_prefix("http_"))?;
            let host = rest.rsplit_once('_')?.0;
            Some(cookie_site(host))
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// The site a cookie's domain belongs to, the way the light engine's jar counts them.
fn cookie_site(domain: &str) -> String {
    crate::net::suffix::site(domain.trim_start_matches('.')).to_string()
}

fn run_ext(p: ICoreWebView2Profile7, wv: ICoreWebView2, mut jobs: Vec<ExtJob>) {
    if jobs.is_empty() {
        return;
    }
    let job = jobs.remove(0);
    let next = p.clone();
    let view = wv.clone();
    let r = unsafe {
        match job {
            ExtJob::Add(dir) => {
                let path = HSTRING::from(dir.as_str());
                p.AddBrowserExtension(
                    &path,
                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| {
                        let result = match (r, e) {
                            (Ok(()), Some(e)) => {
                                let i = ext_info(&e);
                                Ok((i.id, i.name))
                            }
                            (Err(e), _) => Err(e.message().to_string()),
                            _ => Err("no extension".into()),
                        };
                        push(Ev::ExtAdded { dir, result });
                        run_ext(next, view, jobs);
                        Ok(())
                    })),
                )
            }
            ExtJob::Clear(kinds) => match p.cast::<ICoreWebView2Profile2>() {
                Ok(p2) => p2.ClearBrowsingData(
                    COREWEBVIEW2_BROWSING_DATA_KINDS(kinds),
                    &ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                        run_ext(next, view, jobs);
                        Ok(())
                    })),
                ),
                Err(e) => Err(e),
            },
            ExtJob::Cookies => match wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) {
                Ok(m) => m.GetCookies(
                    PCWSTR::null(),
                    &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                        let mut sites: Vec<(String, usize)> = Vec::new();
                        if let Some(l) = list {
                            let mut n = 0u32;
                            let _ = l.Count(&mut n);
                            for i in 0..n {
                                let Ok(c) = l.GetValueAtIndex(i) else { continue };
                                let mut d = PWSTR::null();
                                let _ = c.Domain(&mut d);
                                let s = cookie_site(&take_pwstr(d));
                                match sites.iter_mut().find(|x| x.0 == s) {
                                    Some(x) => x.1 += 1,
                                    None => sites.push((s, 1)),
                                }
                            }
                        }
                        push(Ev::CookieSites(sites));
                        run_ext(next, view, jobs);
                        Ok(())
                    })),
                ),
                Err(e) => Err(e),
            },
            ExtJob::ForgetSite(site) => {
                // every kind of storage, for the site with and without www
                let mut r = Ok(());
                for origin in [format!("https://{site}"), format!("https://www.{site}"), format!("http://{site}")] {
                    let params = format!("{{\"origin\":{},\"storageTypes\":\"all\"}}", json_str(&origin));
                    r = wv.CallDevToolsProtocolMethod(windows::core::w!("Storage.clearDataForOrigin"), &HSTRING::from(params), &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))));
                }
                // cookies set for a parent domain are not the origin's, so they go by name
                if let Ok(m) = wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) {
                    let m2 = m.clone();
                    let s2 = site.clone();
                    let _ = m.GetCookies(
                        PCWSTR::null(),
                        &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                            if let Some(l) = list {
                                let mut n = 0u32;
                                let _ = l.Count(&mut n);
                                for i in 0..n {
                                    let Ok(c) = l.GetValueAtIndex(i) else { continue };
                                    let mut d = PWSTR::null();
                                    let _ = c.Domain(&mut d);
                                    if cookie_site(&take_pwstr(d)) == s2 {
                                        let _ = m2.DeleteCookie(&c);
                                    }
                                }
                            }
                            run_ext(next, view, jobs);
                            Ok(())
                        })),
                    );
                    r
                } else {
                    run_ext(next, view, jobs);
                    r
                }
            }
            ExtJob::List => p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |r, l| {
                push(Ev::ExtList(r.ok().map(|_| ext_list(l).iter().map(ext_info).collect())));
                run_ext(next, view, jobs);
                Ok(())
            }))),
            ExtJob::Remove(_) | ExtJob::Enable(..) => {
                let (id, on) = match job {
                    ExtJob::Enable(id, on) => (id, Some(on)),
                    ExtJob::Remove(id) => (id, None),
                    _ => return,
                };
                p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, l| {
                    let found = ext_list(l).into_iter().find(|e| ext_info(e).id == id);
                    let after = next.clone();
                    let after_view = view.clone();
                    let rest = jobs.clone();
                    let done = match (found, on) {
                        (Some(e), Some(on)) => e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                            run_ext(after, after_view, rest);
                            Ok(())
                        }))),
                        (Some(e), None) => e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                            run_ext(after, after_view, rest);
                            Ok(())
                        }))),
                        (None, _) => Err(windows::core::Error::empty()),
                    };
                    if done.is_err() {
                        run_ext(next, view, jobs);
                    }
                    Ok(())
                })))
            }
        }
    };
    if r.is_err() {
        push(Ev::ExtList(None));
    }
}

pub fn focus(ctl: &ICoreWebView2Controller) {
    unsafe {
        let _ = ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
}

pub fn browser_pid(wv: &ICoreWebView2) -> u32 {
    let mut pid = 0u32;
    unsafe {
        let _ = wv.BrowserProcessId(&mut pid);
    }
    pid
}

/// Private bytes of a process and everything it started, in mb.
pub fn tree_mb(root: u32) -> f32 {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::*;
    if root == 0 {
        return 0.0;
    }
    let mut pairs = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 0.0 };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                pairs.push((e.th32ProcessID, e.th32ParentProcessID));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    let mut set = vec![root];
    let mut k = 0;
    while k < set.len() {
        let p = set[k];
        for &(c, par) in &pairs {
            if par == p && !set.contains(&c) {
                set.push(c);
            }
        }
        k += 1;
    }
    let mut total = 0usize;
    for pid in set {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
                if K32GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb).as_bool() {
                    total += c.PrivateUsage;
                }
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
    total as f32 / (1024.0 * 1024.0)
}

/// Sites that are applications: they get the full engine from the start.
const APPS: &[&str] = &[
    "x.com", "twitter.com", "youtube.com", "youtu.be", "zoom.us", "meet.google.com", "teams.microsoft.com", "teams.live.com", "docs.google.com",
    "drive.google.com", "mail.google.com", "calendar.google.com", "web.whatsapp.com", "discord.com", "app.slack.com", "notion.so", "figma.com",
    "chatgpt.com", "claude.ai", "gemini.google.com", "hackerrank.com", "codesignal.com", "leetcode.com", "instagram.com", "facebook.com",
    "linkedin.com", "www.reddit.com", "netflix.com", "open.spotify.com", "twitch.tv", "outlook.live.com", "outlook.office.com", "replit.com",
    "codepen.io", "maps.google.com", "photos.google.com", "web.telegram.org", "excalidraw.com", "canva.com",
];

pub fn is_app(host: &str) -> bool {
    let h = host.trim_start_matches("www.");
    APPS.iter().any(|a| {
        let a = a.trim_start_matches("www.");
        h == a || h.ends_with(&format!(".{a}"))
    }) || (host == "www.google.com" || host == "google.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_keys_and_hands_over_ours() {
        let (no, yes) = (false, true);
        // (key, ctrl, shift, alt): ours
        for (k, c, s, a) in [
            (b'P', yes, yes, no), (b'U', yes, yes, no), (b'S', yes, yes, no), (b'T', yes, yes, no), (b'N', yes, no, yes), (b'L', yes, no, yes),
            (b'1', no, no, yes), (b'9', yes, no, no), (b'L', yes, no, no), (b'H', yes, no, no), (0xDB, yes, yes, no), (0x25, yes, no, yes), (0x73, no, no, yes), (0x21, yes, no, no),
        ] {
            assert!(ours(k as u32, c, s, a), "{k:#x} ctrl {c} shift {s} alt {a}");
        }
        // the page's: copy, paste, select all, undo, save, find, plain letters and digits
        for (k, c, s, a) in [(b'C', yes, no, no), (b'V', yes, no, no), (b'A', yes, no, no), (b'Z', yes, no, no), (b'S', yes, no, no), (b'F', yes, no, no), (b'P', no, no, no), (b'1', no, yes, no), (b'N', no, no, yes)] {
            assert!(!ours(k as u32, c, s, a), "{k:#x} ctrl {c} shift {s} alt {a}");
        }
    }

    #[test]
    fn finds_a_number_in_an_object() {
        let j = r#"{"layoutViewport":{"width":1},"cssContentSize":{"height":5012.5,"width":1200,"x":0,"y":0}}"#;
        assert_eq!(json_number(j, "cssContentSize", "width"), Some(1200.0));
        assert_eq!(json_number(j, "cssContentSize", "height"), Some(5012.5));
        assert_eq!(json_number(j, "nothing", "width"), None);
    }

    #[test]
    fn a_new_window_always_has_a_site_or_a_stranger_behind_it() {
        assert_eq!(opener_site("https://example.com/a"), "example.com");
        assert_eq!(opener_site("chrome-extension://abc/popup.html"), "extension");
        for odd in ["", "about:blank", "data:text/html,x", "https://kamaitachi.local/settings", "https://KAMAITACHI.local:443/"] {
            assert_eq!(opener_site(odd), "invalid.invalid", "{odd}");
        }
    }
}
