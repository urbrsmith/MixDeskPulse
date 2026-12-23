// 確認と詳細表示で同じ Win32 ダイアログを使い、本文と操作に合わせて配置を変える。

use super::*;
use windows_sys::Win32::{
    Graphics::Dwm::*,
    UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
};

struct Content<'a> {
    title: &'a str,
    body: &'a str,
    confirm: bool,
    batch: Option<&'a Batch>,
}
pub struct Batch {
    pub messages: [String; 8],
    pub counts: [usize; 8],
    pub mode: std::cell::Cell<usize>,
    pub idle: bool,
    pub system: bool,
}

// ダイアログを閉じずに対象範囲とプレビューだけを変更する。
impl Batch {
    // --------------------
    // 対象範囲と調整方式に合わせて件数を更新し、変更がない場合は確定を無効にする。
    unsafe fn update(&self, h: HWND) {
        let mode = self.mode.get();
        for (id, title, uniform) in [
            (203, tr!("基準音量に戻す", "Restore defaults"), false),
            (
                204,
                tr!("すべて同じ音量に揃える", "Set all to the same volume"),
                true,
            ),
        ] {
            let mark = if (mode & batch::UNIFORM != 0) == uniform {
                "●"
            } else {
                "○"
            };
            SetDlgItemTextW(h, id, wide(&format!("{mark}  {title}")).as_ptr());
        }
        SetDlgItemTextW(h, 100, wide(&self.messages[mode]).as_ptr());
        let mark = if mode & 1 != 0 { "☑" } else { "☐" };
        SetDlgItemTextW(
            h,
            201,
            wide(&tf!("{mark}  休止中も含める", "{mark}  Include inactive")).as_ptr(),
        );
        let mark = if mode & 2 != 0 { "☑" } else { "☐" };
        SetDlgItemTextW(
            h,
            202,
            wide(&tf!(
                "{mark}  システム音も含める",
                "{mark}  Include system sounds"
            ))
            .as_ptr(),
        );
        let any = self.counts[mode] > 0;
        EnableWindow(GetDlgItem(h, IDYES), any as i32);
        SetDlgItemTextW(
            h,
            IDNO,
            wide(if any {
                tr!("いいえ", "No")
            } else {
                tr!("閉じる", "Close")
            })
            .as_ptr(),
        );
        InvalidateRect(h, null(), 0);
    }
}

// --------------------
// 一括調整の選択状態を保持したまま、最終確認の結果を呼び出し元へ返す。
pub unsafe fn confirm_batch(h: HWND, b: &Batch) -> bool {
    let c = Content {
        title: tr!("音量の一括調整", "Batch volume"),
        body: &b.messages[b.mode.get()],
        confirm: true,
        batch: Some(b),
    };
    run(h, &c)
}

// --------------------
// 本文とボタンを本体と同じ色で描画し、標準のモーダル操作を保つ。
pub unsafe fn show(owner: HWND, title: &str, body: &str, confirm: bool) -> bool {
    let data = Content {
        title,
        body,
        confirm,
        batch: None,
    };
    run(owner, &data)
}

// --------------------
// モーダル表示中だけ有効なデータを渡し、明示的に承認された場合だけ成功とする。
unsafe fn run(owner: HWND, data: &Content) -> bool {
    DialogBoxParamW(
        GetModuleHandleW(null()),
        101usize as *const u16,
        owner,
        Some(proc),
        data as *const _ as isize,
    ) == IDYES as isize
}

// --------------------
// 使用するボタンと本文の最大サイズから、選択を切り替えても変わらない初期寸法を決める。
unsafe fn init(h: HWND, c: &Content) {
    use windows_sys::Win32::UI::HiDpi::{SetDialogDpiChangeBehavior, DDC_DISABLE_CONTROL_RELAYOUT};

    // 手動配置後に Windows がボタンだけを再拡大しないようにする。
    SetDialogDpiChangeBehavior(
        h,
        DDC_DISABLE_CONTROL_RELAYOUT,
        DDC_DISABLE_CONTROL_RELAYOUT,
    );

    // 非表示のまま残ったリソース上のボタンが本文・決定欄に重ならないようにする。
    for id in 201..=204 {
        let needed = c.batch.is_some_and(|b| match id {
            201 => b.idle,
            202 => b.system,
            _ => true,
        });
        if !needed {
            DestroyWindow(GetDlgItem(h, id));
        }
    }
    let dark = 1i32;
    DwmSetWindowAttribute(
        h,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        4,
    );
    SetWindowTextW(h, wide(c.title).as_ptr());
    let body = GetDlgItem(h, 100);
    let text = wide(c.body);
    SetWindowTextW(body, text.as_ptr());
    let yes = GetDlgItem(h, IDYES);
    let no = GetDlgItem(h, IDNO);
    SetWindowTextW(yes, wide(tr!("はい", "Yes")).as_ptr());
    SetWindowTextW(no, wide(tr!("いいえ", "No")).as_ptr());
    if !c.confirm {
        DestroyWindow(yes);
        SetWindowTextW(no, wide(tr!("閉じる", "Close")).as_ptr());
    }

    // 本文の折り返しを実フォントで測り、親ウィンドウの中央に配置する。
    let mut parent: RECT = std::mem::zeroed();
    GetWindowRect(GetParent(h), &mut parent);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
    let area = info.rcWork;
    let width = 610.min(area.right - area.left - 32);
    let dc = GetDC(body);
    let old = SelectObject(dc, SendMessageW(body, WM_GETFONT, 0, 0) as _);
    let mut size = RECT {
        left: 0,
        top: 0,
        right: width - 40,
        bottom: 0,
    };
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut size,
        DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
    );

    // 最も長いプレビューに合わせ、モードを切り替えても決定ボタンを動かさない。
    if let Some(b) = c.batch {
        for msg in &b.messages {
            let mut bounds = RECT {
                left: 0,
                top: 0,
                right: width - 40,
                bottom: 0,
            };
            DrawTextW(
                dc,
                wide(msg).as_ptr(),
                -1,
                &mut bounds,
                DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
            );
            size.bottom = size.bottom.max(bounds.bottom);
        }
    }
    SelectObject(dc, old);
    ReleaseDC(body, dc);
    let height = size.bottom
        + 94
        + if c.batch.is_some() { 46 } else { 0 }
        + if c.batch.is_some_and(|b| b.idle || b.system) {
            42
        } else {
            0
        };

    // 外枠とタイトルバーを含めて作業領域に収まるよう位置を補正する。
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    AdjustWindowRectEx(
        &mut frame,
        GetWindowLongW(h, GWL_STYLE) as u32,
        0,
        GetWindowLongW(h, GWL_EXSTYLE) as u32,
    );
    let (w, d) = (
        frame.right - frame.left,
        (frame.bottom - frame.top).min(area.bottom - area.top),
    );
    let x = ((parent.left + parent.right - w) / 2)
        .min(area.right - w)
        .max(area.left);
    let y = ((parent.top + parent.bottom - d) / 2)
        .min(area.bottom - d)
        .max(area.top);

    // 配置が決まってから初期状態を反映し、誤操作を避けるため否定側にフォーカスを置く。
    SetWindowPos(h, null_mut(), x, y, w, d, SWP_NOZORDER | SWP_NOACTIVATE);
    layout(h, c);
    if let Some(b) = c.batch {
        b.update(h);
    }
    SendMessageW(h, DM_SETDEFID, IDNO as usize, 0);
    SetFocus(no);
}

// --------------------
// 表示倍率やウィンドウサイズが変わっても、決定ボタンを実際の下端に固定する。
unsafe fn layout(h: HWND, c: &Content) {
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(h, &mut client);
    let (w, d) = (client.right, client.bottom);
    let place = |id, x, y, width, height| {
        let child = GetDlgItem(h, id);
        if !child.is_null() {
            MoveWindow(child, x, y, width, height, 1);
        }
    };
    let pair = (w - 48) / 2;
    let top = if c.batch.is_some() { 62 } else { 18 };
    let bottom = if c.batch.is_some_and(|b| b.idle || b.system) {
        d - 104
    } else {
        d - 60
    };
    place(100, 20, top, w - 40, (bottom - top).max(1));
    place(IDYES, w - 230, d - 49, 100, 33);
    place(IDNO, w - 120, d - 49, 100, 33);
    if let Some(b) = c.batch {
        for (id, show, x, y) in [
            (203, true, 20, 14),
            (204, true, 28 + pair, 14),
            (201, b.idle, 20, d - 94),
            (202, b.system, if b.idle { 28 + pair } else { 20 }, d - 94),
        ] {
            if show {
                place(id, x, y, pair, 34);
                ShowWindow(GetDlgItem(h, id), SW_SHOWNA);
            }
        }
    }
}

// --------------------
// 選択状態と無効状態を背景色で区別し、キーボード操作時のフォーカスも示す。
unsafe fn button(item: &DRAWITEMSTRUCT) {
    let dc = item.hDC;
    let mut r = item.rcItem;
    let mut text = [0u16; 64];
    GetWindowTextW(item.hwndItem, text.as_mut_ptr(), 64);
    let enabled = IsWindowEnabled(item.hwndItem) != 0;
    let highlighted = item.CtlID == IDOK as u32
        || item.CtlID == IDYES as u32
        || text[0] == '☑' as u16
        || text[0] == '●' as u16;
    let fill = if item.itemState & ODS_SELECTED != 0 {
        0x425b74
    } else if !enabled {
        0x202936
    } else if highlighted {
        0x214b47
    } else {
        0x314158
    };
    rect(dc, 0, 0, r.right, r.bottom, fill);
    if item.itemState & ODS_FOCUS != 0 {
        rect(dc, 0, r.bottom - 2, r.right, 2, BLUE);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(
        dc,
        (if !enabled {
            DIM
        } else if highlighted {
            GREEN
        } else {
            FG
        })
        .swap_bytes()
            >> 8,
    );
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut r,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

// --------------------
// 選択の変更では画面を閉じず、承認・取り消しの操作だけでモーダル処理を終える。
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_INITDIALOG => {
            SetWindowLongPtrW(h, GWLP_USERDATA, l);
            init(h, &*(l as *const Content));
            0
        }
        WM_SIZE | WM_SHOWWINDOW => {
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Content;
            if let Some(c) = ptr.as_ref() {
                layout(h, c);
            }
            0
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            SetTextColor(dc, FG.swap_bytes() >> 8);
            SetBkColor(dc, BG.swap_bytes() >> 8);
            SetDCBrushColor(dc, BG.swap_bytes() >> 8);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_DRAWITEM if l != 0 => {
            button(&*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_CLOSE => {
            EndDialog(h, IDNO as isize);
            1
        }

        // 範囲や方式の変更はプレビューにのみ反映し、有効な承認操作と区別する。
        WM_COMMAND => {
            let id = (w & 0xffff) as i32;
            match id {
                201..=204 if IsWindowVisible(GetDlgItem(h, id)) != 0 => {
                    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Content;
                    if let Some(b) = ptr.as_ref().and_then(|c| c.batch) {
                        let mode = b.mode.get();
                        b.mode.set(match id {
                            201 => mode ^ 1,
                            202 => mode ^ 2,
                            203 => mode & !batch::UNIFORM,
                            _ => mode | batch::UNIFORM,
                        });
                        b.update(h);
                    }
                    1
                }
                IDYES
                    if IsWindowVisible(GetDlgItem(h, IDYES)) != 0
                        && IsWindowEnabled(GetDlgItem(h, IDYES)) != 0 =>
                {
                    EndDialog(h, IDYES as isize);
                    1
                }
                IDNO | IDCANCEL | IDOK => {
                    EndDialog(h, IDNO as isize);
                    1
                }
                _ => 0,
            }
        }
        _ => 0,
    }
}
