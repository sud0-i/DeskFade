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
}
impl Session {
    pub fn new(initial: bool) -> Self {
        Self {
            initial,
            desired: None,
        }
    }
    pub unsafe fn change(&mut self, target: Option<bool>) -> bool {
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
        display(list, show)
    }
    pub unsafe fn restore(&mut self) {
        if self.desired.is_some() {
            self.change(Some(self.initial));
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
            assert!(session.change(None));
            assert_ne!(visible(h), initial);
            session.restore();
            assert_eq!(visible(h), initial);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED, 0);
        }
        TEST_LIST.set(null_mut());
        PostThreadMessageW(thread, WM_QUIT, 0, 0);
        owner.join().unwrap();
    }
}
