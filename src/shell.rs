use super::*;

// Accept only the desktop view owned by the shell process.
#[cfg(not(test))]
pub unsafe fn desktop() -> Option<(HWND, HWND, HWND)> {
    let mut pid = 0;
    GetWindowThreadProcessId(GetShellWindow(), &mut pid);
    if pid == 0 {
        return None;
    }
    for class in [w!("Progman"), w!("WorkerW")] {
        let mut host = null_mut();
        loop {
            host = FindWindowExW(null_mut(), host, class, null());
            if host.is_null() {
                break;
            }
            let view = FindWindowExW(host, null_mut(), w!("SHELLDLL_DefView"), null());
            if view.is_null() {
                continue;
            }
            let list = FindWindowExW(view, null_mut(), w!("SysListView32"), null());
            let mut owner = 0;
            if !list.is_null() && GetWindowThreadProcessId(list, &mut owner) != 0 && owner == pid {
                return Some((host, view, list));
            }
        }
    }
    None
}
// Tests can never address Explorer.
#[cfg(test)]
thread_local! { static TEST_LIST: std::cell::Cell<HWND> = const { std::cell::Cell::new(null_mut()) }; }
#[cfg(test)]
pub unsafe fn desktop() -> Option<(HWND, HWND, HWND)> {
    let list = TEST_LIST.get();
    (!list.is_null()).then_some((null_mut(), null_mut(), list))
}
pub unsafe fn visible(h: HWND) -> bool {
    GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0
}
pub unsafe fn blank(p: POINT) -> bool {
    let Some((host, view, list)) = desktop() else {
        return false;
    };
    let hit = WindowFromPoint(p);
    if !visible(list) {
        return hit == view || hit == host;
    }
    if hit != list || !FindWindowExW(list, null_mut(), w!("Edit"), null()).is_null() {
        return false;
    }
    // LVM_GETSELECTEDCOUNT has no cross-process pointer. A busy view vetoes the gesture.
    let mut count = 0;
    SendMessageTimeoutW(list, 0x1032, 0, 0, SMTO_ABORTIFHUNG, 100, &mut count) != 0 && count == 0
}
unsafe fn display(h: HWND, show: bool) -> bool {
    if visible(h) == show {
        return true;
    }
    if ShowWindowAsync(h, if show { SW_SHOWNA } else { SW_HIDE }) == 0 {
        return false;
    }
    // Bound acknowledgement time, never block on a synchronous call into Explorer.
    for _ in 0..25 {
        if IsWindow(h) == 0 {
            return false;
        }
        if visible(h) == show {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    false
}
pub struct Session {
    pub initial: bool,
    pub desired: Option<bool>,
    fade: Option<Fade>,
}
struct Fade {
    list: HWND,
    start: std::time::Instant,
    ms: u32,
    show: bool,
}
impl Session {
    pub fn new(initial: bool) -> Self {
        Self {
            initial,
            desired: None,
            fade: None,
        }
    }
    pub unsafe fn finish(&mut self) {
        if let Some(f) = self.fade.take() {
            if desktop().is_some_and(|d| d.2 == f.list) {
                display(f.list, f.show);
                SetLayeredWindowAttributes(f.list, 0, 255, LWA_ALPHA);
                let style = GetWindowLongW(f.list, GWL_EXSTYLE) as u32;
                SetWindowLongW(f.list, GWL_EXSTYLE, (style & !WS_EX_LAYERED) as i32);
                InvalidateRect(f.list, null(), 1);
            }
        }
    }
    pub unsafe fn frame(&mut self) -> bool {
        let Some(f) = &self.fade else { return false };
        let elapsed = f.start.elapsed().as_millis() as u32;
        if elapsed < f.ms && desktop().is_some_and(|d| d.2 == f.list) {
            let a = (255 * elapsed / f.ms) as u8;
            if SetLayeredWindowAttributes(f.list, 0, if f.show { a } else { 255 - a }, LWA_ALPHA)
                != 0
            {
                return true;
            }
        }
        self.finish();
        false
    }
    pub unsafe fn change(&mut self, target: Option<bool>, ms: u32) -> bool {
        self.finish();
        let Some((_, _, list)) = desktop() else {
            if target.is_some() {
                self.desired = target;
            }
            return false;
        };
        let show = target.unwrap_or_else(|| !visible(list));
        if visible(list) == show {
            if self.desired.is_some() {
                self.desired = Some(show);
            }
            return true;
        }
        self.desired = Some(show);
        if ms > 0 {
            let style = GetWindowLongW(list, GWL_EXSTYLE) as u32;
            if style & WS_EX_LAYERED == 0 {
                SetLastError(0);
                if SetWindowLongW(list, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32) != 0
                    || GetLastError() == 0
                {
                    self.fade = Some(Fade {
                        list,
                        show,
                        ms,
                        start: std::time::Instant::now(),
                    });
                    if SetLayeredWindowAttributes(list, 0, if show { 0 } else { 255 }, LWA_ALPHA)
                        != 0
                        && (!show || display(list, true))
                    {
                        return true;
                    }
                    self.finish();
                }
            }
        }
        display(list, show)
    }
    pub fn animating(&self) -> bool {
        self.fade.is_some()
    }
    pub unsafe fn restore(&mut self) {
        self.finish();
        if self.desired.is_some() {
            self.change(Some(self.initial), 0);
        }
    }
}
#[cfg(test)]
#[test]
fn disposable_window() {
    unsafe {
        let (tx, rx) = std::sync::mpsc::channel();
        let owner = std::thread::spawn(move || {
            let h = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            tx.send((h as usize, GetCurrentThreadId())).unwrap();
            let mut msg = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
            DestroyWindow(h);
        });
        let (handle, thread) = rx.recv().unwrap();
        let h = handle as HWND;
        TEST_LIST.set(h);
        for initial in [false, true] {
            assert!(display(h, initial));
            let mut session = Session::new(initial);
            assert!(session.change(None, 0));
            assert_ne!(visible(h), initial);
            session.restore();
            assert_eq!(visible(h), initial);
            assert!(session.change(None, 120));
            session.restore();
            assert!(!session.animating());
            assert_eq!(visible(h), initial);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED, 0);
        }
        TEST_LIST.set(null_mut());
        PostThreadMessageW(thread, WM_QUIT, 0, 0);
        owner.join().unwrap();
    }
}
