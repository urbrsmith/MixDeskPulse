// ウィンドウの配置、表示モード、タスクバーと通知領域への登録を管理する。

use super::wide;
use std::{cell::Cell, fs, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, Shell::*, WindowsAndMessaging::*},
};

const TRAY: u32 = WM_APP + 31;
const REOPEN: u32 = WM_APP + 32;
thread_local! {
    static RETURN_RECT: Cell<Option<RECT>> = const { Cell::new(None) };
    static COMPACT: Cell<bool> = const { Cell::new(false) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
    static RESTART: Cell<u32> = const { Cell::new(0) };
}

// --------------------
// タスクバーを除いた、ウィンドウに最も近い画面の作業領域を使う。
unsafe fn work(r: &RECT) -> Option<RECT> {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut info) != 0)
        .then_some(info.rcWork)
}

// --------------------
// 復元時は画面内に収め、移動中は端から12ピクセル以内でだけ吸着させる。
fn axis(pos: i32, len: i32, lo: i32, hi: i32, restore: bool) -> i32 {
    let end = (hi - len).max(lo);
    if restore {
        return pos.clamp(lo, end);
    }
    if pos.abs_diff(lo) <= 12 {
        lo
    } else if pos.abs_diff(end) <= 12 {
        end
    } else {
        pos
    }
}

// --------------------
// 幅と高さを変えず、対象モニターの作業領域に合わせて位置を補正する。
unsafe fn adjust(r: &mut RECT, restore: bool) {
    if let Some(w) = work(r) {
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        r.left = axis(r.left, width, w.left, w.right, restore);
        r.top = axis(r.top, height, w.top, w.bottom, restore);
        r.right = r.left + width;
        r.bottom = r.top + height;
    }
}

// --------------------
// クライアント領域に3行が収まるよう、独自ヘッダーを含めて最小サイズを決める。
fn minimum() -> (i32, i32) {
    if compact() {
        return (500, super::meter::START + 3 * super::meter::ROW + 6);
    }
    (super::W, super::TOP + 3 * super::H + 32)
}

// --------------------
// 通常表示と簡易表示で互いの位置・サイズを上書きしないよう保存先を分ける。
fn file() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("MixDesk")
            .join(if compact() {
                "compact-position.txt"
            } else {
                "position.txt"
            }),
    )
}

// --------------------
// 次回の復元用に通常時の矩形だけを記録し、最小化・最大化中の座標は使わない。
unsafe fn save(h: HWND) {
    if RETURN_RECT.get().is_some() {
        return;
    }
    if IsIconic(h) != 0 || IsZoomed(h) != 0 {
        return;
    }
    let Some(path) = file() else { return };
    let mut r = std::mem::zeroed();
    if GetWindowRect(h, &mut r) != 0 && fs::create_dir_all(path.parent().unwrap()).is_ok() {
        let _ = fs::write(
            path,
            format!(
                "{} {} {} {}",
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top
            ),
        );
    }
}

// --------------------
// 保存時からモニター構成が変わっていても操作できる位置と大きさに戻す。
unsafe fn restore(h: HWND) {
    let Some(s) = file().and_then(|p| fs::read_to_string(p).ok()) else {
        return;
    };
    let mut parts = s.split_whitespace().filter_map(|v| {
        v.parse::<i32>()
            .ok()
            .filter(|x| x.unsigned_abs() < 1_000_000)
    });
    let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
        return;
    };
    let mut r = std::mem::zeroed();
    if GetWindowRect(h, &mut r) == 0 {
        return;
    }
    OffsetRect(&mut r, x - r.left, y - r.top);

    // 旧版の位置だけの記録も引き続き読み込む。
    if let (Some(w), Some(d), Some(area)) = (parts.next(), parts.next(), work(&r)) {
        let (mw, mh) = minimum();
        r.right = x + w.min(area.right - area.left).max(mw);
        r.bottom = y + d.min(area.bottom - area.top).max(mh);
    }
    adjust(&mut r, true);
    SetWindowPos(
        h,
        null_mut(),
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

// --------------------
// 登録と削除で同じ通知アイコンを指すよう、ウィンドウと識別番号を共用する。
unsafe fn notify(h: HWND, op: u32) -> bool {
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    n.cbSize = std::mem::size_of_val(&n) as u32;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = GetClassLongPtrW(h, GCLP_HICON) as HICON;
    let tip = wide(tr!(
        "MixDesk Pulse  •  左クリックで表示／収納、右クリックでメニュー",
        "MixDesk Pulse  •  Click to show or hide. Right-click for the menu."
    ));
    n.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(op, &n) != 0
}

// --------------------
// トレイから呼び戻した直後に入力できるよう、表示を復元して前面に出す。
unsafe fn show(h: HWND) {
    ShowWindow(h, SW_RESTORE);
    SetForegroundWindow(h);
}

// --------------------
// 二重起動を防ぎ、手動での再実行時だけ常駐中の画面を呼び戻す。
pub unsafe fn existing(name: *const u16, tray: bool) -> bool {
    // 更新前の常駐版が残っている場合も二重に音量を監視しない。
    let mut old = FindWindowW(name, name);
    if old.is_null() {
        let legacy = wide("MixDesk");
        old = FindWindowW(legacy.as_ptr(), legacy.as_ptr());
    }
    if old.is_null() {
        return false;
    }
    if tray {
        return true;
    }
    PostMessageW(old, REOPEN, 0, 0);
    SetForegroundWindow(old);
    true
}

// --------------------
// 描画と入力判定が同じ表示モードを参照できるようにする。
pub fn compact() -> bool {
    COMPACT.get()
}

// --------------------
// 位置やモードをディスクに保存せず、テスト中の表示だけを切り替える。
#[cfg(test)]
pub fn test_compact(value: bool) {
    COMPACT.set(value);
}

// --------------------
// 二つの表示で位置と大きさを別々に記憶する。
unsafe fn place(h: HWND) {
    if file().is_some_and(|p| p.is_file()) {
        restore(h);
        return;
    }
    let mut r = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let (w, d) = if compact() {
        (580, super::meter::START + 5 * super::meter::ROW + 6)
    } else {
        (super::W, super::TOP + 6 * super::H + 32)
    };
    r.right = r.left + w;
    r.bottom = r.top + d;
    adjust(&mut r, true);
    SetWindowPos(
        h,
        null_mut(),
        r.left,
        r.top,
        w,
        d,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

// --------------------
// 切り替え前に元の配置を保存してから、新しいモードの配置を読み込む。
pub unsafe fn toggle(h: HWND) {
    save(h);
    COMPACT.set(!compact());
    if let Some(path) = file() {
        let _ = fs::write(
            path.with_file_name("view.txt"),
            if compact() { "compact" } else { "normal" },
        );
    }
    place(h);
}

// --------------------
// 起動時の表示モードと位置を復元し、シェルの準備が遅い場合はトレイ登録を再試行する。
pub unsafe fn start(h: HWND) {
    // 対応する Windows では合成時の外枠も本体ウィンドウに限り無効化する。
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    };
    let border = DWMWA_COLOR_NONE;
    DwmSetWindowAttribute(
        h,
        DWMWA_BORDER_COLOR as u32,
        (&border as *const u32).cast(),
        std::mem::size_of_val(&border) as u32,
    );

    // 位置ファイルが表示モードごとに異なるため、先にモードを復元する。
    COMPACT.set(
        file()
            .and_then(|p| fs::read_to_string(p.with_file_name("view.txt")).ok())
            .is_some_and(|s| s == "compact"),
    );
    if compact() {
        place(h)
    } else {
        restore(h)
    }

    // エクスプローラーの再起動通知を受け取れるようにしてからアイコンを登録する。
    RESTART.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    REGISTERED.set(notify(h, NIM_ADD));
    if !REGISTERED.get() {
        SetTimer(h, 3, 3000, None);
    }
}

// --------------------
// 閉じる操作は常に収納する。登録待ちでも EXE の再実行で呼び戻せる。
pub unsafe fn handle(h: HWND, m: u32, w: usize, l: isize) -> Option<isize> {
    if m != 0 && RESTART.get() == m {
        REGISTERED.set(notify(h, NIM_ADD) || notify(h, NIM_MODIFY));
        if !REGISTERED.get() {
            SetTimer(h, 3, 3000, None);
        }
        return Some(0);
    }
    match m {
        // 独自の枠でも最小サイズとタスクバーを除いた作業領域を守る。
        WM_GETMINMAXINFO if l != 0 => {
            let (x, y) = minimum();
            let limits = &mut *(l as *mut MINMAXINFO);
            limits.ptMinTrackSize = POINT { x, y };
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) != 0 {
                let a = info.rcWork;
                limits.ptMaxPosition = POINT {
                    x: a.left - info.rcMonitor.left,
                    y: a.top - info.rcMonitor.top,
                };
                limits.ptMaxSize = POINT {
                    x: a.right - a.left,
                    y: a.bottom - a.top,
                };
            }
            return Some(0);
        }

        // サインイン直後に Explorer の準備が整っていなければ再登録を待つ。

        // シェルが起動途中の場合だけ登録を再試行し、成功したらタイマーを止める。
        WM_TIMER if w == 3 => {
            if REGISTERED.get() || notify(h, NIM_ADD) || notify(h, NIM_MODIFY) {
                REGISTERED.set(true);
                KillTimer(h, 3);
            }
            return Some(0);
        }
        WM_MOVING if l != 0 => {
            adjust(&mut *(l as *mut RECT), false);
            return Some(1);
        }
        WM_EXITSIZEMOVE | WM_ENDSESSION => save(h),

        // 最小化と閉じる操作は位置を保存して収納し、監視を継続する。
        WM_SYSCOMMAND if matches!(w as u32 & 0xfff0, SC_MINIMIZE | SC_CLOSE) => {
            save(h);
            ShowWindow(h, SW_HIDE);
            return Some(0);
        }
        WM_CLOSE => {
            save(h);
            ShowWindow(h, SW_HIDE);
            return Some(0);
        }
        WM_DESTROY if RESTART.get() != 0 => {
            save(h);
            notify(h, NIM_DELETE);
            REGISTERED.set(false);
        }
        REOPEN => {
            show(h);
            return Some(0);
        }

        // 確認画面が開いている間は、トレイからの表示切り替えと終了を受け付けない。
        TRAY => {
            if IsWindowEnabled(h) == 0 {
                return Some(0);
            }
            match l as u32 {
                // 左クリックだけ表示を切り替える。メニューの「開く」は常に表示する。
                WM_LBUTTONUP => {
                    if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                        SendMessageW(h, WM_CLOSE, 0, 0);
                    } else {
                        show(h);
                    }
                }
                WM_RBUTTONUP => {
                    let id = crate::popup::choose(
                        h,
                        &[
                            (1, tr!("MixDesk Pulse を開く", "Open MixDesk Pulse").into()),
                            (2, tr!("終了", "Exit").into()),
                        ],
                        None,
                        true,
                    );
                    match id {
                        1 => show(h),
                        2 => {
                            DestroyWindow(h);
                        }
                        _ => (),
                    }
                }
                _ => (),
            }
            return Some(0);
        }
        _ => (),
    }
    None
}

// --------------------
// 負の座標を含むモニターでの吸着と、画面外からの復元を検証する。
#[test]
fn edges() {
    assert_eq!(axis(-1911, 900, -1920, 0, false), -1920);
    assert_eq!(axis(1009, 900, 0, 1920, false), 1020);
    assert_eq!(axis(34, 800, 0, 1080, false), 34);
    assert_eq!(axis(-1200, 900, 0, 1920, true), 0);
    assert_eq!(axis(950, 800, 0, 1040, true), 240);
}

// --------------------
// トレイの登録や自動起動とは独立に、タスクバーの表示だけを保存する。
pub fn load_taskbar() -> bool {
    file()
        .and_then(|p| fs::read_to_string(p.with_file_name("taskbar.txt")).ok())
        .is_some_and(|v| v.trim() == "1")
}

// --------------------
// タスクバーと Alt+Tab の表示を Windows の拡張ウィンドウスタイルで切り替える。
pub fn taskbar_style(on: bool) -> u32 {
    if on {
        WS_EX_APPWINDOW
    } else {
        WS_EX_TOOLWINDOW
    }
}

// --------------------
// 設定の保存に成功した後で、現在のウィンドウにも表示方法を反映する。
pub unsafe fn change_taskbar(h: HWND, on: bool) -> std::io::Result<()> {
    let path = file()
        .ok_or(std::io::ErrorKind::NotFound)?
        .with_file_name("taskbar.txt");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, if on { "1" } else { "0" })?;
    let old = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    let new = (old & !(WS_EX_TOOLWINDOW | WS_EX_APPWINDOW)) | taskbar_style(on);

    // シェルが表示対象を再判定するよう、いったん非表示にしてから枠を更新する。
    let maximized = IsZoomed(h) != 0;
    ShowWindow(h, SW_HIDE);
    SetWindowLongW(h, GWL_EXSTYLE, new as i32);
    SetWindowPos(
        h,
        null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
    );
    ShowWindow(h, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
    SetForegroundWindow(h);
    Ok(())
}

// --------------------
// 言語変更時に通知領域の説明だけを更新する。
pub(super) unsafe fn refresh_tip(h: HWND) {
    if REGISTERED.get() {
        notify(h, NIM_MODIFY);
    }
}

// --------------------
// 簡易表示から開いた設定だけ一時的に詳細表示の最小寸法を確保する。
pub(super) unsafe fn begin_settings(h: HWND) {
    if !compact() {
        return;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    RETURN_RECT.set(Some(r));
    COMPACT.set(false);
    let (w, d) = minimum();
    r.right = r.right.max(r.left + w);
    r.bottom = r.bottom.max(r.top + d);
    adjust(&mut r, true);
    SetWindowPos(
        h,
        null_mut(),
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

// --------------------
// 設定用の寸法を保存せず、元の簡易表示へ戻す。
pub(super) unsafe fn end_settings(h: HWND) {
    if let Some(r) = RETURN_RECT.take() {
        COMPACT.set(true);
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
