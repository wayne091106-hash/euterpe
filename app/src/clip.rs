//! Songs whose YouTube address was copied somewhere else. Only text that holds such an address is looked at; nothing else is kept or sent.
use crate::{player::view, App};
use euterpe_core::import::{links, Link};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use windows_sys::Win32::{Foundation::HGLOBAL, System::{DataExchange::*, Memory::{GlobalLock, GlobalSize, GlobalUnlock}}};

const TEXT: u32 = 13;
/// Text on the clipboard, up to a few thousand characters. Longer text is not a copied address.
fn text() -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(TEXT) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let r = (|| { let h = GetClipboardData(TEXT) as HGLOBAL; if h.is_null() { return None; } let n = GlobalSize(h) / 2; if n == 0 || n > 4096 { return None; } let p = GlobalLock(h) as *const u16; if p.is_null() { return None; } let s = std::slice::from_raw_parts(p, n); let e = s.iter().position(|c| *c == 0).unwrap_or(n); let t = String::from_utf16_lossy(&s[..e]); GlobalUnlock(h); Some(t) })();
        CloseClipboard(); r
    }
}
pub fn watch(app: Arc<App>) {
    let _ = std::thread::Builder::new().name("copied".into()).stack_size(512 << 10).spawn(move || {
        let mut last = unsafe { GetClipboardSequenceNumber() };
        loop {
            // The number changes with every copy, so nothing is opened while nothing happens.
            std::thread::sleep(Duration::from_millis(900)); let n = unsafe { GetClipboardSequenceNumber() }; if n == last { continue; } last = n; if !app.player.settings.lock().copied { continue; }
            let Some(l) = text().map(|t| links(&t)) else { continue }; let mut new = false;
            for x in l.into_iter().take(10) { if let Link::Song(i) = x { if app.copied.lock().iter().any(|t| t.id == i) || app.player.current().is_some_and(|c| c.id == i) { continue; } app.client.turn_soon("next"); if let Ok(t) = app.client.track(&i) { let _ = app.db.put(std::slice::from_ref(&t)); let mut c = app.copied.lock(); c.insert(0, t); c.truncate(20); new = true; } } }
            if new { let v = json!(app.copied.lock().iter().map(view).collect::<Vec<_>>()); (app.emit)("copied", v); }
        }
    });
}
