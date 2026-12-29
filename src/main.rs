#![windows_subsystem = "windows"]
mod config;
mod shell;
mod ui;
use config::*;
use shell::*;
use std::{
    fs,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW, RemoteDesktop::*, SystemInformation::GetTickCount,
            Threading::*,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
const CLASS: *const u16 = w!("DeskFade.Local.02");
const INPUT: u32 = WM_APP + 1;
const ACTION: u32 = WM_APP + 2;
const TRAY: u32 = WM_APP + 3;
const RECOVER: u32 = WM_APP + 4;
const APPLY: u32 = WM_APP + 5;
const IDLE: usize = 1;
const ANIMATE: usize = 2;
const RETRY: usize = 3;
static THREAD: AtomicU32 = AtomicU32::new(0);
static DRAG: AtomicU32 = AtomicU32::new(0);
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[cfg(test)]
fn notice(s: &str) {
    panic!("{s}")
}
#[cfg(not(test))]
fn notice(s: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(s).as_ptr(), w!("DeskFade"), MB_ICONWARNING);
    }
}
unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == 0 {
        let event = &*(lp as *const MSLLHOOKSTRUCT);
        let kind = wp as u32;
        if event.flags & 1 == 0
            && (matches!(kind, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN)
                || (kind == WM_MOUSEMOVE && DRAG.load(Ordering::Relaxed) == 1))
        {
            let xy = (event.pt.x as u32 as u64) | ((event.pt.y as u32 as u64) << 32);
            PostThreadMessageW(
                THREAD.load(Ordering::Relaxed),
                INPUT,
                ((kind as usize) << 32) | event.time as usize,
                xy as isize,
            );
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        ACTION | TRAY | WM_HOTKEY | WM_TIMER | WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
            PostThreadMessageW(GetCurrentThreadId(), m, w, l);
            1
        }
        WM_CLOSE | WM_ENDSESSION if m == WM_CLOSE || w != 0 => {
            PostQuitMessage(0);
            0
        }
        _ if m >= 0xc000 && m == RegisterWindowMessageW(w!("TaskbarCreated")) => {
            PostThreadMessageW(GetCurrentThreadId(), RECOVER, 0, 0);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe fn idle_delay(seconds: u32) -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if GetLastInputInfo(&mut info) == 0 {
        return seconds * 1000;
    }
    (seconds * 1000).saturating_sub(GetTickCount().wrapping_sub(info.dwTime))
}
unsafe fn schedule(h: HWND, c: &Settings, s: &mut Session) {
    KillTimer(h, IDLE);
    if c.idle_seconds > 0 && s.desired != Some(false) {
        SetTimer(h, IDLE, c.idle_seconds * 1000, None);
    }
    if s.animating() && SetTimer(h, ANIMATE, 16, None) == 0 {
        s.finish();
    }
}
unsafe fn bind(h: HWND, c: &Settings) -> HHOOK {
    let (flags, key) = c.binding().unwrap();
    if c.hotkey && RegisterHotKey(h, 1, flags | MOD_NOREPEAT, key) == 0 {
        notice("Hotkey unavailable / Клавиша занята")
    }
    let hook = if c.double_click || c.show_on_drag {
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null()), 0)
    } else {
        null_mut()
    };
    if hook.is_null() && (c.double_click || c.show_on_drag) {
        notice("Mouse hook unavailable / Мышь недоступна")
    }
    if c.tray {
        ui::tray(h, true);
    }
    hook
}
unsafe fn unbind(h: HWND, hook: HHOOK, c: &Settings) {
    if !hook.is_null() {
        UnhookWindowsHookEx(hook);
    }
    if c.hotkey {
        UnregisterHotKey(h, 1);
    }
    if c.tray {
        ui::tray(h, false);
    }
    DRAG.store(0, Ordering::Relaxed);
}
unsafe fn run(command: Option<Command>) -> i32 {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let lock = CreateMutexW(null(), 0, w!("Local\\DeskFade.01"));
    if lock.is_null() {
        return 1;
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(lock);
        for _ in 0..25 {
            let other = FindWindowW(CLASS, null());
            if !other.is_null() {
                return (PostMessageW(
                    other,
                    ACTION,
                    command.unwrap_or(Command::Settings) as usize,
                    0,
                ) == 0) as i32;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        return 1;
    }
    let result = serve(command);
    CloseHandle(lock);
    result
}
unsafe fn serve(command: Option<Command>) -> i32 {
    if matches!(command, Some(Command::Quit | Command::Restore)) {
        return 0;
    }
    let Ok(exe) = std::env::current_exe() else {
        return 1;
    };
    let path = exe.with_extension("toml");
    let mut c = match fs::read_to_string(&path) {
        Ok(raw) => match Settings::parse(&raw) {
            Some(c) => c,
            None => {
                notice("Invalid deskfade.toml / Ошибка в deskfade.toml");
                return 1;
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(e) => {
            notice(&e.to_string());
            return 1;
        }
    };
    let Some((_, _, list)) = desktop() else {
        notice("Explorer desktop unavailable / Рабочий стол не найден");
        return 1;
    };
    let mut state = Session::new(visible(list));
    let module = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        lpszClassName: CLASS,
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        CLASS,
        null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        module,
        null(),
    );
    if h.is_null() {
        return 1;
    }
    THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    WTSRegisterSessionNotification(h, 0);
    let mut hook = bind(h, &c);
    let mut panel = ui::Panel::default();
    let mut prev = None;
    let mut down = None;
    let mut retries = 0;
    if let Some(cmd) = command.or_else(|| c.hide_on_start.then_some(Command::Hide)) {
        PostMessageW(h, ACTION, cmd as usize, 0);
    }
    schedule(h, &c, &mut state);
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if !msg.hwnd.is_null() {
            if !panel.dialog(&msg) {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            continue;
        }
        let cmd = match msg.message {
            INPUT => {
                let p = POINT {
                    x: msg.lParam as i32,
                    y: (msg.lParam >> 32) as i32,
                };
                let now = (msg.wParam as u32, p.x, p.y);
                let dx = GetSystemMetrics(SM_CXDOUBLECLK) as u32 / 2;
                let dy = GetSystemMetrics(SM_CYDOUBLECLK) as u32 / 2;
                match (msg.wParam >> 32) as u32 {
                    WM_LBUTTONDOWN => {
                        down = Some(now);
                        if c.show_on_drag
                            && desktop().is_some_and(|(_, _, l)| !visible(l))
                            && !blank(p)
                        {
                            DRAG.store(1, Ordering::Relaxed);
                        }
                        continue;
                    }
                    WM_MOUSEMOVE => {
                        if GetAsyncKeyState(1) >= 0 {
                            DRAG.store(0, Ordering::Relaxed);
                            continue;
                        }
                        if DRAG.load(Ordering::Relaxed) == 0 || !blank(p) {
                            continue;
                        }
                        DRAG.store(0, Ordering::Relaxed);
                        down = None;
                        prev = None;
                        Command::Show
                    }
                    WM_LBUTTONUP => {
                        DRAG.store(0, Ordering::Relaxed);
                        let before = prev.take();
                        if !c.double_click
                            || !down
                                .take()
                                .is_some_and(|a| pair(a, now, GetDoubleClickTime(), dx, dy))
                            || !blank(p)
                        {
                            continue;
                        }
                        if !before.is_some_and(|a| pair(a, now, GetDoubleClickTime(), dx, dy)) {
                            prev = Some(now);
                            continue;
                        }
                        Command::Toggle
                    }
                    _ => {
                        prev = None;
                        down = None;
                        continue;
                    }
                }
            }
            ACTION => {
                let Some(cmd) = Command::decode(msg.wParam) else {
                    continue;
                };
                cmd
            }
            TRAY if matches!(msg.lParam as u32, WM_LBUTTONUP | WM_RBUTTONUP) => Command::Settings,
            WM_HOTKEY if msg.wParam == 1 => Command::Toggle,
            APPLY => {
                if let Some(next) = panel.save(&c, &path) {
                    unbind(h, hook, &c);
                    c = next;
                    hook = bind(h, &c);
                    prev = None;
                    down = None;
                    schedule(h, &c, &mut state);
                    panel.close();
                }
                continue;
            }
            RECOVER | WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
                if msg.message == RECOVER && c.tray {
                    ui::tray(h, true);
                }
                if msg.message == RECOVER
                    || (msg.message == WM_WTSSESSION_CHANGE && msg.wParam == 8)
                    || (msg.message == WM_POWERBROADCAST && matches!(msg.wParam, 7 | 18))
                {
                    retries = 8;
                    SetTimer(h, RETRY, 750, None);
                }
                continue;
            }
            WM_TIMER if msg.wParam == RETRY => {
                retries -= 1;
                if retries <= 0
                    || (desktop().is_some()
                        && state.desired.is_none_or(|show| state.change(Some(show), 0)))
                {
                    KillTimer(h, RETRY);
                }
                continue;
            }
            WM_TIMER if msg.wParam == ANIMATE => {
                if !state.frame() {
                    KillTimer(h, ANIMATE);
                }
                continue;
            }
            WM_TIMER if msg.wParam == IDLE && c.idle_seconds > 0 => {
                KillTimer(h, IDLE);
                let delay = idle_delay(c.idle_seconds);
                if delay > 0 || GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0 {
                    SetTimer(h, IDLE, delay.max(500), None);
                    continue;
                }
                Command::Hide
            }
            _ => continue,
        };
        match cmd {
            Command::Quit => break,
            Command::Settings => panel.open(&c),
            Command::Version => (),
            _ => {
                let target = match cmd {
                    Command::Restore => Some(state.initial),
                    Command::Show => Some(true),
                    Command::Hide => Some(false),
                    _ => None,
                };
                if !state.change(target, c.fade_ms) {
                    retries = 5;
                    SetTimer(h, RETRY, 500, None);
                }
                schedule(h, &c, &mut state);
            }
        }
    }
    panel.close();
    unbind(h, hook, &c);
    state.restore();
    WTSUnRegisterSessionNotification(h);
    DestroyWindow(h);
    0
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = args.first().and_then(|a| Command::parse(a));
    if args.len() > 1 || (!args.is_empty() && command.is_none()) {
        std::process::exit(2)
    }
    if command == Some(Command::Version) {
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        }
        println!("DeskFade {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    std::process::exit(unsafe { run(command) })
}
