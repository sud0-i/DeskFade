use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
const GDIPLUS: i32 = 48;
// Win32 MAKEINTRESOURCEW(1) from build.rs, not a string address.
const APP_ICON: *const u16 = std::ptr::without_provenance(1);
const SS_CENTERIMAGE: u32 = 0x200;
const EM_SETMARGINS: u32 = 0xd3;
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
    data.hIcon = LoadIconW(GetModuleHandleW(null()), APP_ICON);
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
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
const FONT: i32 = 0;
const TITLE: i32 = 8;
const CARD: i32 = 16;
const NIGHT: i32 = 24;
const ACCENT: i32 = 32;
const FIELD: i32 = 40;

unsafe fn rounded(dc: HDC, r: RECT, radius: i32, color: u32) {
    // GDI RoundRect has hard 1-pixel steps, especially at 96 DPI.
    let mut graphics = null_mut();
    let mut path = null_mut();
    let mut fill = null_mut();
    let argb = 0xff000000 | (color.swap_bytes() >> 8);
    let ok = gp::GdipCreateFromHDC(dc, &mut graphics) == 0
        && gp::GdipCreatePath(0, &mut path) == 0
        && gp::GdipCreateSolidFill(argb, &mut fill) == 0
        && gp::GdipSetSmoothingMode(graphics, gp::SmoothingModeAntiAlias) == 0;
    let d = radius.min(r.right - r.left).min(r.bottom - r.top);
    let corners = [
        (r.left, r.top, 180.),
        (r.right - d, r.top, 270.),
        (r.right - d, r.bottom - d, 0.),
        (r.left, r.bottom - d, 90.),
    ];
    let drawn = ok
        && corners
            .into_iter()
            .all(|(x, y, start)| gp::GdipAddPathArcI(path, x, y, d, d, start, 90.) == 0)
        && gp::GdipClosePathFigure(path) == 0
        && gp::GdipFillPath(graphics, fill.cast(), path) == 0;
    if !fill.is_null() {
        gp::GdipDeleteBrush(fill.cast());
    }
    if !path.is_null() {
        gp::GdipDeletePath(path);
    }
    if !graphics.is_null() {
        gp::GdipDeleteGraphics(graphics);
    }
    if drawn {
        return;
    }
    let brush = CreateSolidBrush(color);
    let old = SelectObject(dc, brush);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}
unsafe fn draw_button(h: HWND, d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let id = d.CtlID;
    let night = GetWindowLongPtrW(h, NIGHT) != 0;
    let accent = GetWindowLongPtrW(h, ACCENT) as u32;
    let s = |x: i32| x * GetDpiForWindow(h) as i32 / 96;
    let mut r = d.rcItem;
    let mut ink = if night { 0xf6f6f6 } else { 0x232323 };
    let pressed = d.itemState & ODS_SELECTED != 0;
    let card = GetWindowLongPtrW(h, CARD) as HBRUSH;
    let bg = GetWindowLongPtrW(h, GWLP_USERDATA) as HBRUSH;
    let align = if id >= 10 {
        FillRect(dc, &r, card);
        let on = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) != 0;
        let disabled = IsWindowEnabled(d.hwndItem) == 0;
        if disabled {
            ink = 0x888888;
        }
        let y = r.bottom / 2;
        let x = r.right - s(40);
        let track = if disabled {
            0x999999
        } else if on {
            accent
        } else if night {
            0x656565
        } else {
            0x888888
        };
        rounded(
            dc,
            RECT {
                left: x,
                top: y - s(10),
                right: r.right,
                bottom: y + s(10),
            },
            s(20),
            track,
        );
        let cx = if on { r.right - s(10) } else { x + s(10) };
        let a = s(if pressed { 8 } else { 7 });
        rounded(
            dc,
            RECT {
                left: cx - a,
                top: y - a,
                right: cx + a,
                bottom: y + a,
            },
            2 * a,
            if night && on { 0x1c1c1c } else { 0xffffff },
        );
        DT_LEFT
    } else {
        FillRect(dc, &r, bg);
        if id == 1 {
            ink = if night { 0x151515 } else { 0xffffff };
        }
        let fill = if id == 1 {
            accent
        } else if night {
            0x404040
        } else {
            0xffffff
        };
        if id != 3 || pressed {
            rounded(
                dc,
                r,
                s(12),
                if pressed {
                    (fill & 0xfefefe) >> 1 | 0x505050
                } else {
                    fill
                },
            );
        }
        if id == 3 {
            DT_LEFT
        } else {
            DT_CENTER
        }
    };
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), 128);
    let old = SelectObject(dc, GetWindowLongPtrW(h, FONT) as HFONT);
    SetTextColor(dc, ink);
    SetBkMode(dc, TRANSPARENT as i32);
    DrawTextW(
        dc,
        buf.as_ptr(),
        n,
        &mut r,
        align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    SelectObject(dc, old);
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(dc, &r);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let brush = GetWindowLongPtrW(h, GWLP_USERDATA);
    let night = GetWindowLongPtrW(h, NIGHT) != 0;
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
            10..=15 if wp >> 16 == 0 => {
                let b = lp as HWND;
                SetWindowLongPtrW(
                    b,
                    GWLP_USERDATA,
                    (GetWindowLongPtrW(b, GWLP_USERDATA) == 0) as isize,
                );
                InvalidateRect(b, null(), 0);
                if wp == 10 {
                    EnableWindow(
                        GetDlgItem(h, 20),
                        GetWindowLongPtrW(b, GWLP_USERDATA) as i32,
                    );
                }
                0
            }
            _ => DefWindowProcW(h, m, wp, lp),
        },
        WM_DRAWITEM if lp != 0 => {
            draw_button(h, &*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX if brush != 0 => {
            let id = GetDlgCtrlID(lp as HWND);
            let dc = wp as HDC;
            SetTextColor(dc, if night { 0xf6f6f6 } else { 0x242424 });
            SetBkMode(dc, TRANSPARENT as i32);
            match id {
                30..=32 => brush,
                20..=25 => {
                    SetBkColor(dc, if night { 0x414141 } else { 0xf2f2f2 });
                    GetWindowLongPtrW(h, FIELD)
                }
                _ => GetWindowLongPtrW(h, CARD),
            }
        }
        WM_ERASEBKGND if brush != 0 => {
            let dc = wp as HDC;
            let mut rect = std::mem::zeroed();
            GetClientRect(h, &mut rect);
            FillRect(dc, &rect, brush as HBRUSH);
            let s = |v: i32| v * GetDpiForWindow(h) as i32 / 96;
            for (top, bottom) in [(42, 252), (294, 416), (458, 548)] {
                rounded(
                    dc,
                    RECT {
                        left: s(18),
                        top: s(top),
                        right: s(462),
                        bottom: s(bottom),
                    },
                    s(16),
                    if night { 0x303030 } else { 0xffffff },
                );
            }
            1
        }
        WM_NCDESTROY => {
            let token = GetWindowLongPtrW(h, GDIPLUS);
            if token != 0 {
                gp::GdiplusShutdown(token as usize);
            }
            for field in [FONT, TITLE, CARD, FIELD, GWLP_USERDATA] {
                let object = GetWindowLongPtrW(h, field);
                if object != 0 {
                    DeleteObject(object as HGDIOBJ);
                }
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
            hIcon: LoadIconW(module, APP_ICON),
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hInstance: module,
            cbWndExtra: 56,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            ..std::mem::zeroed()
        });
        let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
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
            scale(496),
            scale(660),
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        SetThreadDpiAwarenessContext(previous);
        if h.is_null() {
            return;
        }
        self.h = h;
        let mut token = 0;
        let gp_input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..std::mem::zeroed()
        };
        if gp::GdiplusStartup(&mut token, &gp_input, null_mut()) == 0 {
            SetWindowLongPtrW(h, GDIPLUS, token as isize);
        }
        let night = dark(c);
        SetWindowLongPtrW(h, NIGHT, night as isize);
        for (field, light, dark) in [
            (GWLP_USERDATA, 0xf7f5f4, 0x202020),
            (CARD, 0xffffff, 0x303030),
            (FIELD, 0xf2f2f2, 0x414141),
        ] {
            SetWindowLongPtrW(
                h,
                field,
                CreateSolidBrush(if night { dark } else { light }) as isize,
            );
        }
        for (attr, value) in [(20, night as u32), (33, 2), (38, 2)] {
            DwmSetWindowAttribute(h, attr, (&value as *const u32).cast(), 4);
        }
        let mut argb = 0;
        let mut opaque = 0;
        let mut accent = if night { 0xffce68 } else { 0xb65c00 };
        if DwmGetColorizationColor(&mut argb, &mut opaque) == 0 {
            let rgb = argb.swap_bytes() >> 8;
            let luma = ((rgb & 255) * 299 + ((rgb >> 8) & 255) * 587 + (rgb >> 16) * 114) / 1000;
            if night {
                accent = if luma < 150 {
                    ((rgb & 0xfefefe) >> 1) + 0x808080
                } else {
                    rgb
                };
            } else {
                accent = if luma > 125 {
                    (rgb & 0xfefefe) >> 1
                } else {
                    rgb
                };
            }
        }
        SetWindowLongPtrW(h, ACCENT, accent as isize);
        for (id, size, weight) in [(FONT, 15, 400), (TITLE, 17, 600)] {
            let font = CreateFontW(
                -scale(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI Variable Text"),
            );
            SetWindowLongPtrW(h, id, font as isize);
        }
        let control = |kind, label: &str, id: usize, style, x, y, width, height| {
            let child = CreateWindowExW(
                0,
                kind,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                scale(x),
                scale(y),
                scale(width),
                scale(height),
                h,
                id as HMENU,
                module,
                null(),
            );
            let font = if (30..=32).contains(&id) { TITLE } else { FONT };
            SendMessageW(child, WM_SETFONT, GetWindowLongPtrW(h, font) as usize, 1);
            child
        };
        for (i, (en, rus, y)) in [
            ("Desktop icons", "Значки рабочего стола", 13),
            ("Startup and tray", "Запуск и трей", 265),
            ("Appearance", "Оформление", 429),
        ]
        .into_iter()
        .enumerate()
        {
            control(
                w!("STATIC"),
                if ru { rus } else { en },
                30 + i,
                0,
                22,
                y,
                420,
                24,
            );
        }
        self.auto = startup();
        for (i, (en, rus, checked, y)) in [
            ("Global shortcut", "Горячая клавиша", c.hotkey, 88),
            (
                "Double-click empty space",
                "Двойной щелчок по фону",
                c.double_click,
                49,
            ),
            (
                "Hide icons on launch",
                "Скрывать значки при запуске",
                c.hide_on_start,
                300,
            ),
            (
                "Show icons while dragging",
                "Показывать при перетаскивании",
                c.show_on_drag,
                167,
            ),
            (
                "Show tray icon",
                "Значок в области уведомлений",
                c.tray,
                374,
            ),
            (
                "Start with Windows",
                "Запускать вместе с Windows",
                self.auto.unwrap_or(false),
                337,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let child = control(
                w!("BUTTON"),
                if ru { rus } else { en },
                10 + i,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                34,
                y,
                412,
                35,
            );
            SetWindowLongPtrW(child, GWLP_USERDATA, checked as isize);
            if i == 5 && self.auto.is_none() {
                EnableWindow(child, 0);
            }
        }
        let mut keys = c.modifiers.clone();
        keys.push(c.key.clone());
        for (i, (en, rus, y)) in [
            ("Shortcut", "Сочетание", 126),
            (
                "Hide after, sec (0 = off)",
                "Скрыть через, с (0 = выкл.)",
                207,
            ),
            ("Theme", "Тема", 466),
            ("Language", "Язык", 505),
        ]
        .into_iter()
        .enumerate()
        {
            control(
                w!("STATIC"),
                if ru { rus } else { en },
                40 + i,
                SS_CENTERIMAGE,
                34,
                y,
                244,
                32,
            );
            if i < 2 {
                let val = if i == 0 {
                    keys.join(" + ")
                } else {
                    c.idle_seconds.to_string()
                };
                let edit = control(
                    w!("EDIT"),
                    &val,
                    20 + i,
                    WS_TABSTOP
                        | ES_AUTOHSCROLL as u32
                        | WS_BORDER
                        | if i == 1 { ES_NUMBER as u32 } else { 0 },
                    282,
                    y + 3,
                    164,
                    26,
                );
                SendMessageW(edit, EM_SETMARGINS, 3, scale(7) as isize * 65537);
                if i == 0 && !c.hotkey {
                    EnableWindow(edit, 0);
                }
            } else {
                let combo = control(
                    w!("COMBOBOX"),
                    "",
                    22 + i,
                    WS_TABSTOP | CBS_DROPDOWNLIST as u32,
                    282,
                    y + 3,
                    164,
                    150,
                );
                let items = if i == 2 {
                    [
                        ("system", "System", "Как в Windows"),
                        ("light", "Light", "Светлая"),
                        ("dark", "Dark", "Тёмная"),
                    ]
                } else {
                    [
                        ("system", "System", "Как в Windows"),
                        ("ru", "Русский", "Русский"),
                        ("en", "English", "English"),
                    ]
                };
                for (n, (value, en, rus)) in items.into_iter().enumerate() {
                    SendMessageW(
                        combo,
                        CB_ADDSTRING,
                        0,
                        wide(if ru { rus } else { en }).as_ptr() as isize,
                    );
                    if value == if i == 2 { &c.theme } else { &c.language } {
                        SendMessageW(combo, CB_SETCURSEL, n, 0);
                    }
                }
            }
        }
        for (id, en, rus, x, width) in [
            (3, "Quit DeskFade", "Выйти из DeskFade", 22, 175),
            (2, "Cancel", "Отмена", 222, 105),
            (1, "Save", "Сохранить", 337, 125),
        ] {
            control(
                w!("BUTTON"),
                if ru { rus } else { en },
                id,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                x,
                565,
                width,
                36,
            );
        }
        // Keep Tab aligned with the visual order, independent of the control IDs.
        for id in [11, 10, 20, 13, 21, 12, 15, 14, 24, 25, 3, 2, 1] {
            SetWindowPos(
                GetDlgItem(h, id),
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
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
        let check = |id| GetWindowLongPtrW(GetDlgItem(self.h, id), GWLP_USERDATA) != 0;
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
        let combo = |id| SendDlgItemMessageW(self.h, id, CB_GETCURSEL, 0, 0) as usize;
        let mut keys: Vec<String> = field(20).split('+').map(|s| s.trim().into()).collect();
        next.key = keys.pop()?.to_ascii_uppercase();
        next.modifiers = keys;
        next.idle_seconds = field(21).parse().unwrap_or(u32::MAX);
        next.theme = (*["system", "light", "dark"].get(combo(24))?).into();
        next.language = (*["system", "ru", "en"].get(combo(25))?).into();
        let raw = toml::to_string_pretty(&next).ok()?;
        if Settings::parse(&raw).is_none() {
            notice("A–Z, 0–9, F1–F24 (≠ F12)\nCtrl + Alt + Shift + Win\n0–86400 s");
            return None;
        }
        if let Err(e) = config::save_atomic(path, raw.as_bytes()) {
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
            assert_eq!(panel.save(&settings, &path), Some(settings.clone()));
            SendDlgItemMessageW(panel.h, 11, BM_CLICK, 0, 0);
            SetDlgItemTextW(panel.h, 20, w!("F9"));
            SetDlgItemTextW(panel.h, 21, w!("45"));
            let saved = panel.save(&settings, &path).unwrap();
            assert!(!saved.double_click);
            assert_eq!(saved.binding(), Some((0, 120)));
            assert_eq!(saved.idle_seconds, 45);
            let h = panel.h;
            panel.close();
            assert_eq!(IsWindow(h), 0);
        }
        fs::remove_file(path).unwrap();
    }
}
