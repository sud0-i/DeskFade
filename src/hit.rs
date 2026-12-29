//! MSAA hit testing runs outside the mouse hook and the message pump.
use super::*;
use std::ffi::c_void;
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::{
    System::{Com::*, Variant::*},
    UI::Accessibility::AccessibleObjectFromPoint,
};

pub const BACKGROUND: u32 = WM_APP + 10;
pub const ITEM: u32 = WM_APP + 11;
static BUSY: AtomicBool = AtomicBool::new(false);

// IAccessible inherits IDispatch. windows-sys exposes only a void pointer.
// Keep the ABI prefix through get_accRole in the same order as oleacc.h.
#[repr(C)]
struct AccessibleVTable {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    dispatch: [usize; 4],
    parent: usize,
    child_count: usize,
    child: usize,
    name: usize,
    value: usize,
    description: usize,
    role: unsafe extern "system" fn(*mut c_void, VARIANT, *mut VARIANT) -> i32,
}
const LIST: i32 = 0x21;
const LIST_ITEM: i32 = 0x22;

unsafe fn role_at(p: POINT) -> Option<(i32, i32)> {
    let mut object = null_mut();
    let mut child: VARIANT = std::mem::zeroed();
    if AccessibleObjectFromPoint(p, &mut object, &mut child) != 0 || object.is_null() {
        return None;
    }
    let table = &**(object as *const *const AccessibleVTable);
    let mut role: VARIANT = std::mem::zeroed();
    let result = (table.role)(object, child, &mut role);
    (table.release)(object);
    let answer = if result == 0
        && role.Anonymous.Anonymous.vt == VT_I4
        && child.Anonymous.Anonymous.vt == VT_I4
    {
        Some((
            role.Anonymous.Anonymous.Anonymous.lVal,
            child.Anonymous.Anonymous.Anonymous.lVal,
        ))
    } else {
        None
    };
    VariantClear(&mut role);
    VariantClear(&mut child);
    answer
}
fn accepts(kind: u32, hit: Option<(i32, i32)>) -> bool {
    matches!(
        (kind, hit),
        (BACKGROUND, Some((LIST, 0))) | (ITEM, Some((LIST_ITEM, _)))
    )
}
pub unsafe fn explorer_view(p: POINT) -> bool {
    let hit = WindowFromPoint(p);
    let root = GetAncestor(hit, GA_ROOT);
    let mut buf = [0u16; 64];
    let len = GetClassNameW(root, buf.as_mut_ptr(), 64);
    if !buf[..len as usize]
        .iter()
        .copied()
        .eq("CabinetWClass".encode_utf16())
    {
        return false;
    }
    let len = GetClassNameW(hit, buf.as_mut_ptr(), 64);
    matches!(
        String::from_utf16_lossy(&buf[..len as usize]).as_str(),
        "DirectUIHWND" | "SysListView32" | "Microsoft.UI.Content.DesktopChildSiteBridge"
    )
}
// Keep at most one outstanding cross-process call. Ignore late responses.
pub fn check(kind: u32, epoch: u32, a: POINT, b: POINT) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let thread = THREAD.load(Ordering::Relaxed);
    let start = std::time::Instant::now();
    if std::thread::Builder::new()
        .spawn(move || unsafe {
            if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0 {
                let valid = accepts(kind, role_at(a))
                    && ((a.x == b.x && a.y == b.y) || accepts(kind, role_at(b)));
                CoUninitialize();
                if valid && start.elapsed().as_millis() < 400 {
                    PostThreadMessageW(thread, kind, epoch as usize, 0);
                }
            }
            BUSY.store(false, Ordering::Release);
        })
        .is_err()
    {
        BUSY.store(false, Ordering::Release);
    }
}
#[test]
fn rejects_items_and_unknown_providers() {
    assert!(accepts(BACKGROUND, Some((LIST, 0))));
    assert!(!accepts(BACKGROUND, Some((LIST, 3))));
    assert!(!accepts(BACKGROUND, Some((LIST_ITEM, 0))));
    assert!(!accepts(BACKGROUND, None));
    assert!(accepts(ITEM, Some((LIST_ITEM, 1))));
    assert!(!accepts(ITEM, Some((0x2a, 0))));
}

// Needs an interactive Windows session, so headless CI runs only the policy test.
#[test]
#[ignore = "interactive MSAA check on a temporary Win32 list"]
fn native_list_hit_test() {
    use windows_sys::Win32::UI::Controls::*;
    unsafe {
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        InitCommonControls();
        let list = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("SysListView32"),
            null(),
            WS_POPUP | LVS_LIST,
            40,
            40,
            360,
            160,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!list.is_null());
        let mut name = wide("DeskFade test");
        let item = LVITEMW {
            mask: LVIF_TEXT,
            pszText: name.as_mut_ptr(),
            ..std::mem::zeroed()
        };
        assert_eq!(
            SendMessageW(list, LVM_INSERTITEMW, 0, &item as *const _ as isize),
            0
        );
        ShowWindow(list, SW_SHOWNOACTIVATE);
        UpdateWindow(list);
        let mut label: RECT = std::mem::zeroed();
        label.left = LVIR_LABEL as i32;
        assert_ne!(
            SendMessageW(list, LVM_GETITEMRECT, 0, &mut label as *mut _ as isize),
            0
        );
        let mut a = POINT {
            x: label.left + 4,
            y: label.top + 5,
        };
        let mut b = POINT { x: 250, y: 125 };
        ClientToScreen(list, &mut a);
        ClientToScreen(list, &mut b);
        let item = role_at(a);
        let empty = role_at(b);
        DestroyWindow(list);
        CoUninitialize();
        eprintln!("MSAA item {item:?}, background {empty:?}");
        assert!(accepts(ITEM, item));
        assert!(!accepts(BACKGROUND, item));
        assert!(accepts(BACKGROUND, empty));
    }
}
