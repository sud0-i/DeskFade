#![windows_subsystem = "windows"]
use std::{fs, ptr::{null, null_mut}, sync::atomic::{AtomicU32, Ordering}};
use windows_sys::{w, Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{WindowsAndMessaging::*, HiDpi::*, Input::KeyboardAndMouse::*},
}};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    key: char,
    double_click: bool,
    idle_seconds: u32,
}

fn parse(s: &str) -> Option<Settings> {
    let c: Settings = toml::from_str(s).ok()?;
    (c.key.is_ascii_alphabetic() && c.idle_seconds <= 86400).then_some(c)
}

fn notice(s: &str, flags: u32) -> i32 {
    let text: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), w!("DeskFade"), flags) }
}

// Search only top-level desktop hosts. An ordinary Explorer folder must never match.
unsafe fn desktop() -> Option<(HWND, HWND, HWND)> {
    for class in [w!("Progman"), w!("WorkerW")] {
        let mut host = null_mut();
        loop {
            host = FindWindowExW(null_mut(), host, class, null());
            if host.is_null() { break; }
            let view = FindWindowExW(host, null_mut(), w!("SHELLDLL_DefView"), null());
            if view.is_null() { continue; }
            let list = FindWindowExW(view, null_mut(), w!("SysListView32"), null());
            if !list.is_null() { return Some((host, view, list)); }
        }
    }
    None
}

unsafe fn visible(list: HWND) -> bool {
    GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE != 0
}

unsafe fn set_icons(show: bool) -> bool {
    let Some((_, view, list)) = desktop() else { return false };
    if visible(list) == show { return true; }
    // Same Explorer command as View > Show desktop icons. Never send a pointer.
    let mut result = 0;
    SendMessageTimeoutW(view, WM_COMMAND, 0x7402, 0, SMTO_ABORTIFHUNG, 750, &mut result) != 0
}

unsafe fn blank(p: POINT) -> bool {
    let Some((host, view, list)) = desktop() else { return false };
    let hit = WindowFromPoint(p);
    if !visible(list) { return hit == view || hit == host; }
    if hit != list { return false; }
    // After mouse-up a clicked icon is selected. Fail closed if Explorer is busy.
    let mut count = 0;
    SendMessageTimeoutW(list, 0x1032, 0, 0, SMTO_ABORTIFHUNG, 120, &mut count) != 0 && count == 0
}

const CLICK: u32 = WM_APP + 1;
static THREAD: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == 0 && wp == WM_LBUTTONUP as usize {
        let event = &*(lp as *const MSLLHOOKSTRUCT);
        if event.flags & 1 == 0 {
            let xy = (event.pt.x as u32 as u64) | ((event.pt.y as u32 as u64) << 32);
            PostThreadMessageW(THREAD.load(Ordering::Relaxed), CLICK, event.time as usize, xy as isize);
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

type Click = (u32, i32, i32);
fn pair(a: Click, b: Click, ms: u32, dx: u32, dy: u32) -> bool {
    b.0.wrapping_sub(a.0) <= ms && a.1.abs_diff(b.1) <= dx && a.2.abs_diff(b.2) <= dy
}

unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let Ok(exe) = std::env::current_exe() else { return };
    let path = exe.with_extension("toml");
    let lock = CreateMutexW(null(), 0, w!("Local\\DeskFade.01"));
    if lock.is_null() { notice("Не удалось создать мьютекс.", MB_ICONERROR); return; }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        let choice = notice("DeskFade уже работает.\nДа — открыть настройки в Блокноте.\nНет — закрыть DeskFade.\nОтмена — оставить как есть.", MB_YESNOCANCEL);
        if choice == IDYES {
            if !path.exists() && fs::write(&path, include_str!("../deskfade.example.toml")).is_err() {
                notice("Нет доступа к папке с программой.", MB_ICONERROR); return;
            }
            let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
        } else if choice == IDNO {
            let win = FindWindowW(w!("Static"), w!("DeskFade.Local.01"));
            if !win.is_null() {
                PostThreadMessageW(GetWindowThreadProcessId(win, null_mut()), WM_APP + 2, 0, 0);
            }
        }
        return;
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => include_str!("../deskfade.example.toml").into(),
        Err(e) => { notice(&e.to_string(), MB_ICONERROR); return; }
    };
    let Some(cfg) = parse(raw.trim_start_matches('\u{feff}')) else { notice("Проверьте deskfade.toml.", MB_ICONERROR); return };
    let initial = desktop().map(|(_,_,l)| visible(l));
    if initial.is_none() { notice("Рабочий стол Проводника не найден.", MB_ICONERROR); return; }
    if RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, cfg.key.to_ascii_uppercase() as u32) == 0 {
        notice("Сочетание занято. Измените key в deskfade.toml.", MB_ICONERROR); return;
    }
    let win = CreateWindowExW(0, w!("Static"), w!("DeskFade.Local.01"), WS_POPUP,
        0,0,0,0,null_mut(),null_mut(),GetModuleHandleW(null()), null());
    if win.is_null() { notice("Не удалось создать служебное окно.", MB_ICONERROR); return; }
    let mut msg: MSG = std::mem::zeroed();
    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
    THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    let hook = if cfg.double_click {
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null()), 0)
    } else { null_mut() };
    if cfg.double_click && hook.is_null() { notice("Доступна только горячая клавиша.", MB_ICONWARNING); }
    let timer = if cfg.idle_seconds > 0 { SetTimer(null_mut(), 0, 1000, None) } else { 0 };
    let mut prev = None;
    let mut changed = false;
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let show = match msg.message {
            CLICK => {
                let p = POINT { x: msg.lParam as i32, y: (msg.lParam >> 32) as i32 };
                let now = (msg.wParam as u32, p.x, p.y);
                let double = prev.take().is_some_and(|a| pair(a, now, GetDoubleClickTime(),
                    GetSystemMetrics(SM_CXDOUBLECLK) as u32 / 2, GetSystemMetrics(SM_CYDOUBLECLK) as u32 / 2));
                if !blank(p) { continue; }
                if !double { prev = Some(now); continue; }
                None
            }
            id if id == WM_APP + 2 => break,
            WM_HOTKEY if msg.wParam == 1 => None,
            WM_TIMER if timer != 0 && msg.wParam == timer => {
                let mut info = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
                if GetLastInputInfo(&mut info) == 0 ||
                    (windows_sys::Win32::System::SystemInformation::GetTickCount()).wrapping_sub(info.dwTime) < cfg.idle_seconds * 1000 ||
                    GetAsyncKeyState(1) < 0 { continue; }
                Some(false)
            }
            _ => { TranslateMessage(&msg); DispatchMessageW(&msg); continue; }
        };
        if let Some((_,_,list)) = desktop() {
            let target = show.unwrap_or_else(|| !visible(list));
            if visible(list) != target && set_icons(target) { changed = true; }
        }
    }
    if !hook.is_null() { UnhookWindowsHookEx(hook); }
    if timer != 0 { KillTimer(null_mut(), timer); }
    if changed { set_icons(initial.unwrap()); }
    DestroyWindow(win);
    CloseHandle(lock);
}

fn main() { unsafe { run() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn config() {
        let s = include_str!("../deskfade.example.toml");
        assert_eq!(parse(s).unwrap().key, 'D');
        assert!(parse(&s.replace("D\"", "1\"")).is_none());
        assert!(parse(&s.replace("seconds = 0", "seconds = 86401")).is_none());
    }
    #[test] fn clicks() {
        assert!(pair((u32::MAX,-2,0), (35,-1,0), 500,2,2));
        assert!(!pair((1,1,1), (503,1,1), 500,2,2));
        assert!(!pair((1,1,1), (10,9,1), 500,2,2));
    }
}
