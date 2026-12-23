// 選択操作は Windows に任せ、ドロップダウンとトレイメニューを同じ配色で描く。

use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, ODT_MENU};

const PANEL: u32 = 0x1b2330;
const HOVER: u32 = 0x314965;
thread_local! {
    static TITLES: RefCell<Vec<(usize, Vec<u16>)>> = const { RefCell::new(Vec::new()) };
}

// --------------------
// Windows から返される項目番号で、現在開いているメニューだけを参照する。
fn title(id: u32) -> Option<Vec<u16>> {
    TITLES.with(|list| {
        list.borrow()
            .iter()
            .find(|(key, _)| *key == id as usize)
            .map(|(_, s)| s.clone())
    })
}

// --------------------
// Windows に選択やキャンセルを任せ、メニュー項目の寸法と描画だけを共通化する。
pub unsafe fn choose(
    h: HWND,
    items: &[(usize, String)],
    current: Option<usize>,
    tray: bool,
) -> i32 {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    let brush = CreateSolidBrush(PANEL.swap_bytes() >> 8);
    let mut info: MENUINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND;
    info.hbrBack = brush;
    SetMenuInfo(menu, &info);

    // メニュー表示中の描画要求に備えて項目名を一時保存し、終了後に元の状態へ戻す。
    let previous = TITLES.replace(items.iter().map(|(id, s)| (*id, wide(s))).collect());
    for (id, _) in items {
        let flags = MF_OWNERDRAW | if Some(*id) == current { MF_CHECKED } else { 0 };
        AppendMenuW(menu, flags, *id, null());
    }
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    if tray {
        SetForegroundWindow(h);
    }
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | if tray { TPM_RIGHTBUTTON } else { 0 };
    let id = TrackPopupMenu(menu, flags, p.x, p.y, 0, h, null());
    DestroyMenu(menu);
    TITLES.replace(previous);
    DeleteObject(brush);
    if tray {
        PostMessageW(h, WM_NULL, 0, 0);
    }
    id
}

// --------------------
// 親画面が操作中でも描画要求に応答するため、画面状態を借用する前に処理する。
pub unsafe fn handle(h: HWND, m: u32, l: isize) -> bool {
    if l == 0 {
        return false;
    }
    match m {
        WM_MEASUREITEM => {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType != ODT_MENU {
                return false;
            }
            let Some(text) = title(item.itemID) else {
                return false;
            };
            let dc = GetDC(h);
            let mut size: RECT = std::mem::zeroed();
            DrawTextW(
                dc,
                text.as_ptr(),
                -1,
                &mut size,
                DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT,
            );
            ReleaseDC(h, dc);
            item.itemWidth = (size.right + 52).clamp(116, 700) as u32;
            item.itemHeight = (size.bottom + 12).max(29) as u32;
            true
        }

        // 他のコントロールの描画通知を誤って処理しないよう、種別と項目番号を照合する。
        WM_DRAWITEM => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType != ODT_MENU {
                return false;
            }
            let Some(text) = title(item.itemID) else {
                return false;
            };
            let dc = item.hDC;
            let mut r = item.rcItem;
            let selected = item.itemState & ODS_SELECTED != 0;
            let checked = item.itemState & windows_sys::Win32::UI::Controls::ODS_CHECKED != 0;
            let saved = SaveDC(dc);
            rect(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                if selected { HOVER } else { PANEL },
            );
            SetBkMode(dc, TRANSPARENT as i32);
            if checked {
                let mid = (r.top + r.bottom) / 2;
                rect(dc, r.left + 11, mid - 3, 6, 6, GREEN);
            }
            SetTextColor(dc, (if checked { GREEN } else { FG }).swap_bytes() >> 8);
            r.left += 26;
            r.right -= 10;
            DrawTextW(
                dc,
                text.as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            RestoreDC(dc, saved);
            true
        }
        _ => false,
    }
}
