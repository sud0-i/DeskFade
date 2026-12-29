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
pub unsafe fn surface(p: POINT) -> Option<(HWND, bool)> {
    let hit = WindowFromPoint(p);
    let mut pid = 0;
    let mut shell = 0;
    GetWindowThreadProcessId(hit, &mut pid);
    GetWindowThreadProcessId(GetShellWindow(), &mut shell);
    if pid == 0 || pid != shell {
        return None;
    }
    let (host, view, list) = desktop()?;
    let shown = visible(list);
    let candidate = if shown {
        hit == list && FindWindowExW(list, null_mut(), w!("Edit"), null()).is_null()
    } else {
        hit == host || hit == view
    };
    candidate.then_some((list, shown))
}

pub struct Session {
    pub initial: bool,
    pub desired: Option<bool>,
    pub pending: bool,
}
impl Session {
    pub fn new(initial: bool) -> Self {
        Self {
            initial,
            desired: None,
            pending: false,
        }
    }
    // Queue the newest intent even if an earlier, opposite request has
    // not yet been applied by the shell.
    pub unsafe fn change(&mut self, target: Option<bool>) -> bool {
        let Some((_, _, list)) = desktop() else {
            if target.is_some() {
                self.desired = target;
                self.pending = true;
            }
            return false;
        };
        let observed = visible(list);
        let last = if self.pending {
            self.desired.unwrap_or(observed)
        } else {
            observed
        };
        let show = target.unwrap_or(!last);
        let supersedes = self.pending && self.desired != Some(show);
        if !supersedes && observed == show {
            if self.desired.is_some() {
                self.desired = Some(show);
            }
            self.pending = false;
            return true;
        }
        self.desired = Some(show);
        self.pending = true;
        ShowWindowAsync(list, if show { SW_SHOWNA } else { SW_HIDE });
        false
    }
    pub unsafe fn confirmed(&mut self) -> bool {
        let Some((_, _, list)) = desktop() else {
            return false;
        };
        if self.desired.is_none_or(|show| visible(list) == show) {
            self.pending = false;
            true
        } else {
            false
        }
    }
    pub unsafe fn restore(&mut self) {
        if self.desired.is_some() {
            self.change(Some(self.initial));
        }
    }
}

#[cfg(test)]
fn wait_for(list: HWND, show: bool) {
    let start = std::time::Instant::now();
    while unsafe { visible(list) } != show {
        assert!(start.elapsed().as_secs() < 2);
        std::thread::sleep(std::time::Duration::from_millis(2));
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
            ShowWindowAsync(h, if initial { SW_SHOWNA } else { SW_HIDE });
            wait_for(h, initial);
            let mut session = Session::new(initial);
            assert!(!session.change(None));
            wait_for(h, !initial);
            assert!(session.confirmed());
            assert_ne!(visible(h), initial);
            session.restore();
            wait_for(h, session.initial);
            assert_eq!(visible(h), initial);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED, 0);
        }
        let mut rapid = Session::new(true);
        rapid.change(None);
        rapid.change(None);
        SendMessageW(h, WM_NULL, 0, 0);
        wait_for(h, true);
        assert_eq!(rapid.desired, Some(true));
        // Use the real Windows timer queue with a disposable list. Each new
        // reveal must arm a fresh deadline, regardless of intervening input.
        let host = CreateWindowExW(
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
        assert!(!host.is_null());
        let mut timer = AutoHide::default();
        let mut session = Session::new(true);
        for seconds in [1, 5] {
            session.change(Some(true));
            wait_for(h, true);
            assert!(session.confirmed());
            let start = GetTickCount64();
            timer.sync(host, seconds, false);
            let deadline = timer.deadline.unwrap();
            assert!(deadline >= start + u64::from(seconds) * 1000);
            timer.sync(host, seconds, false);
            assert_eq!(timer.deadline, Some(deadline));
            let mut msg = std::mem::zeroed();
            loop {
                assert!(GetTickCount64() < deadline + 4000, "timer did not fire");
                if PeekMessageW(&mut msg, host, WM_TIMER, WM_TIMER, PM_REMOVE) != 0
                    && msg.wParam == IDLE
                    && timer.expired(host)
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(GetTickCount64() >= deadline);
            session.change(Some(false));
            wait_for(h, false);
            assert!(session.confirmed());
            eprintln!(
                "Reveal {seconds}s, hidden after {} ms",
                GetTickCount64() - start
            );
            timer.sync(host, seconds, false);
            assert!(!visible(h));
            assert!(timer.deadline.is_none());
        }
        session.restore();
        wait_for(h, session.initial);
        timer.sync(host, 5, false);
        assert!(!timer.expired(host));
        timer.sync(host, 0, true);
        assert!(!timer.expired(host));
        DestroyWindow(host);
        TEST_LIST.set(null_mut());
        PostThreadMessageW(thread, WM_QUIT, 0, 0);
        owner.join().unwrap();
    }
}
