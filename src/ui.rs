use super::*;
use windows_sys::Win32::{
    Globalization::GetUserDefaultUILanguage, Graphics::Dwm::*, System::Registry::*, UI::Shell::*,
};
pub unsafe fn tray(h: HWND, add: bool) {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of_val(&data) as u32;
    data.hWnd = h;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    data.uCallbackMessage = TRAY;
    data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    data.szTip[..9].copy_from_slice(&wide("DeskFade"));
    Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data);
}
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
unsafe fn startup() -> Option<bool> {
    let mut buf = [0u16; 1024];
    let mut len = 2048;
    match RegGetValueW(
        HKEY_CURRENT_USER,
        RUN,
        w!("DeskFade"),
        RRF_RT_REG_SZ,
        null_mut(),
        buf.as_mut_ptr().cast(),
        &mut len,
    ) {
        ERROR_FILE_NOT_FOUND => Some(false),
        ERROR_SUCCESS if buf.get(..len as usize / 2) == Some(start_command().as_slice()) => {
            Some(true)
        }
        _ => None,
    }
}
fn start_command() -> Vec<u16> {
    wide(&format!(
        "\"{}\"",
        std::env::current_exe().unwrap().display()
    ))
}
unsafe fn set_startup(on: bool) -> bool {
    if startup() != Some(!on) {
        return false;
    }
    let mut k = null_mut();
    if RegCreateKeyExW(
        HKEY_CURRENT_USER,
        RUN,
        0,
        null(),
        0,
        KEY_SET_VALUE,
        null(),
        &mut k,
        null_mut(),
    ) != 0
    {
        return false;
    }
    let data = start_command();
    let result = if on {
        RegSetValueExW(
            k,
            w!("DeskFade"),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    } else {
        RegDeleteValueW(k, w!("DeskFade"))
    };
    RegCloseKey(k);
    result == 0
}
unsafe fn dark(c: &Settings) -> bool {
    if c.theme != "system" {
        return c.theme == "dark";
    }
    let mut value = 1u32;
    RegGetValueW(
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut value as *mut u32).cast(),
        &mut 4,
    );
    value == 0
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let brush = GetWindowLongPtrW(h, GWLP_USERDATA);
    match m {
        WM_COMMAND => match wp & 65535 {
            1 => {
                PostThreadMessageW(GetCurrentThreadId(), APPLY, 0, 0);
                0
            }
            2 => {
                DestroyWindow(h);
                0
            }
            3 => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, m, wp, lp),
        },
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN if brush != 0 => {
            SetTextColor(wp as HDC, 0xf5f5f5);
            SetBkColor(wp as HDC, 0x262626);
            brush
        }
        WM_ERASEBKGND if brush != 0 => {
            let mut rect = std::mem::zeroed();
            GetClientRect(h, &mut rect);
            FillRect(wp as HDC, &rect, brush as HBRUSH);
            1
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER,
            );
            0
        }
        WM_NCDESTROY => {
            let font = GetWindowLongPtrW(h, 0);
            if font != 0 {
                DeleteObject(font as HGDIOBJ);
            }
            if brush != 0 {
                DeleteObject(brush as HGDIOBJ);
            }
            DefWindowProcW(h, m, wp, lp)
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
#[derive(Default)]
pub struct Panel {
    h: HWND,
    auto: Option<bool>,
}
impl Panel {
    pub unsafe fn dialog(&self, msg: &MSG) -> bool {
        IsWindow(self.h) != 0 && IsDialogMessageW(self.h, msg) != 0
    }
    pub unsafe fn close(&mut self) {
        if IsWindow(self.h) != 0 {
            DestroyWindow(self.h);
        }
        self.h = null_mut();
    }
    pub unsafe fn open(&mut self, c: &Settings) {
        if IsWindow(self.h) != 0 {
            ShowWindow(self.h, SW_RESTORE);
            SetForegroundWindow(self.h);
            return;
        }
        let ru = c.language == "ru"
            || (c.language == "system" && GetUserDefaultUILanguage() & 1023 == 25);
        let class = w!("DeskFade.Settings");
        let module = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hInstance: module,
            cbWndExtra: 8,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            ..std::mem::zeroed()
        });
        let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let h = CreateWindowExW(
            0,
            class,
            if ru {
                w!("DeskFade   •   Настройки")
            } else {
                w!("DeskFade   •   Settings")
            },
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(440),
            scale(555),
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return;
        }
        self.h = h;
        let night = dark(c);
        if night {
            SetWindowLongPtrW(h, GWLP_USERDATA, CreateSolidBrush(0x262626) as isize);
        }
        for (attr, value) in [(20, night as u32), (33, 2), (38, 2)] {
            DwmSetWindowAttribute(h, attr, (&value as *const u32).cast(), 4);
        }
        let mut argb = 0;
        let mut opaque = 0;
        if DwmGetColorizationColor(&mut argb, &mut opaque) == 0 {
            let accent = argb.swap_bytes() >> 8;
            DwmSetWindowAttribute(
                h,
                DWMWA_BORDER_COLOR as u32,
                (&accent as *const u32).cast(),
                4,
            );
        }
        let font = CreateFontW(
            -scale(16),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        SetWindowLongPtrW(h, 0, font as isize);
        let control = |kind, label: &str, id: usize, style, x, y, width| {
            let child = CreateWindowExW(
                0,
                kind,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                scale(x),
                scale(y),
                scale(width),
                scale(27),
                h,
                id as HMENU,
                module,
                null(),
            );
            SendMessageW(child, WM_SETFONT, font as usize, 1);
            child
        };
        self.auto = startup();
        for (i, (en, rus, checked)) in [
            ("Global hotkey", "Глобальная клавиша", c.hotkey),
            (
                "Double-click empty space",
                "Двойной щелчок по фону",
                c.double_click,
            ),
            (
                "Hide icons on launch",
                "Скрывать при запуске",
                c.hide_on_start,
            ),
            (
                "Show while dragging to desktop",
                "Показывать при перетаскивании",
                c.show_on_drag,
            ),
            ("Notification area icon", "Значок в трее", c.tray),
            (
                "Start with Windows",
                "Запускать вместе с Windows",
                self.auto.unwrap_or(false),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let child = control(
                w!("BUTTON"),
                if ru { rus } else { en },
                10 + i,
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                22,
                12 + i as i32 * 31,
                376,
            );
            SendMessageW(child, BM_SETCHECK, checked as usize, 0);
            if i == 5 && self.auto.is_none() {
                EnableWindow(child, 0);
            }
        }
        for (i, (en, rus, val)) in [
            ("Key", "Клавиша", c.key.clone()),
            ("Modifiers (+)", "Модификаторы (+)", c.modifiers.join("+")),
            (
                "Idle, s  (0 = off)",
                "Простой, с  (0 = выкл.)",
                c.idle_seconds.to_string(),
            ),
            (
                "Fade, ms  (0 = off)",
                "Анимация, мс  (0 = выкл.)",
                c.fade_ms.to_string(),
            ),
            ("Theme", "Тема", c.theme.clone()),
            ("Language", "Язык", c.language.clone()),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 210 + i as i32 * 38;
            control(w!("STATIC"), if ru { rus } else { en }, 0, 0, 22, y, 202);
            if i < 4 {
                control(
                    w!("EDIT"),
                    &val,
                    20 + i,
                    WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                    228,
                    y,
                    167,
                );
            } else {
                let combo = CreateWindowExW(
                    0,
                    w!("COMBOBOX"),
                    null(),
                    WS_VISIBLE | WS_CHILD | WS_TABSTOP | CBS_DROPDOWNLIST as u32,
                    scale(228),
                    scale(y),
                    scale(167),
                    scale(155),
                    h,
                    (20 + i) as HMENU,
                    module,
                    null(),
                );
                SendMessageW(combo, WM_SETFONT, font as usize, 1);
                for (n, item) in if i == 4 {
                    ["system", "light", "dark"]
                } else {
                    ["system", "ru", "en"]
                }
                .iter()
                .enumerate()
                {
                    SendMessageW(combo, CB_ADDSTRING, 0, wide(item).as_ptr() as isize);
                    if val == *item {
                        SendMessageW(combo, CB_SETCURSEL, n, 0);
                    }
                }
            }
        }
        for (id, en, rus, x) in [
            (3, "Quit", "Выйти", 22),
            (2, "Cancel", "Отмена", 155),
            (1, "Save", "Сохранить", 280),
        ] {
            control(
                w!("BUTTON"),
                if ru { rus } else { en },
                id,
                WS_TABSTOP,
                x,
                452,
                115,
            );
        }
        if !cfg!(test) {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
    }
    pub unsafe fn save(&self, c: &Settings, path: &std::path::Path) -> Option<Settings> {
        if IsWindow(self.h) == 0 {
            return None;
        }
        let check = |id| SendDlgItemMessageW(self.h, id, BM_GETCHECK, 0, 0) == 1;
        let field = |id| {
            let mut buf = [0u16; 128];
            let n = GetDlgItemTextW(self.h, id, buf.as_mut_ptr(), 128);
            String::from_utf16_lossy(&buf[..n as usize])
                .trim()
                .to_string()
        };
        let mut next = c.clone();
        next.hotkey = check(10);
        next.double_click = check(11);
        next.hide_on_start = check(12);
        next.show_on_drag = check(13);
        next.tray = check(14);
        next.key = field(20);
        next.modifiers = if field(21).is_empty() {
            vec![]
        } else {
            field(21).split('+').map(|s| s.trim().into()).collect()
        };
        next.idle_seconds = field(22).parse().unwrap_or(u32::MAX);
        next.fade_ms = field(23).parse().unwrap_or(u32::MAX);
        next.theme = field(24);
        next.language = field(25);
        let raw = toml::to_string_pretty(&next).ok()?;
        if Settings::parse(&raw).is_none() {
            notice("A–Z, 0–9, F1–F24 (≠ F12)\nCtrl + Alt + Shift + Win\n0–86400 s / 0–2000 ms");
            return None;
        }
        if let Err(e) = fs::write(path, raw) {
            notice(&e.to_string());
            return None;
        }
        if !cfg!(test) && self.auto.is_some_and(|old| old != check(15)) && !set_startup(check(15)) {
            notice("Startup unchanged / Автозагрузка не изменена")
        }
        Some(next)
    }
}
#[test]
fn hidden_panel_roundtrip() {
    unsafe {
        let mut panel = Panel::default();
        let path = std::env::temp_dir().join(format!("deskfade-test-{}.toml", std::process::id()));
        for (language, theme) in [("ru", "dark"), ("en", "light")] {
            let settings = Settings {
                language: language.into(),
                theme: theme.into(),
                ..Settings::default()
            };
            panel.open(&settings);
            assert_ne!(IsWindow(panel.h), 0);
            assert_eq!(panel.save(&settings, &path), Some(settings));
            let h = panel.h;
            panel.close();
            assert_eq!(IsWindow(h), 0);
        }
        fs::remove_file(path).unwrap();
    }
}
