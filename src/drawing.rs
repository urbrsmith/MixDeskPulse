// 一覧と各ダイアログで共有する配色、描画処理、アイコンの寿命を管理する。

use super::*;

pub(super) const W: i32 = 914;
pub(super) const ICON_WIDTH: i32 = 36;
pub(super) const ACTION_X: i32 = W - 16 - ICON_WIDTH;
pub(super) const MUTE_TOP: i32 = 1;
pub(super) const RESTORE_TOP: i32 = 33;
pub(super) const ACTION_HEIGHT: i32 = 29;
pub(super) const TOP: i32 = 116;
pub(super) const H: i32 = 66;
pub(super) const BG: u32 = 0x10151e;
pub(super) const FG: u32 = 0xe6edf7;
pub(super) const DIM: u32 = 0x9eafc6;
pub(super) const GREEN: u32 = 0x55dec0;
pub(super) const BLUE: u32 = 0x79afff;
pub(super) const GOLD: u32 = 0xffbf69;

// --------------------
// 詳細表示では3本の長さを固定し、名前と出力先が広がった分だけ描画と操作位置を右に移す。
pub(super) fn tracks(extra: i32) -> [(i32, i32); 3] {
    [(341 + extra, 180), (553 + extra, 130), (714 + extra, 130)]
}

// --------------------
// 配色指定を GDI の色形式に変換し、指定範囲を単色で塗る。
pub(super) unsafe fn rect(dc: HDC, x: i32, y: i32, w: i32, h: i32, c: u32) {
    let b = CreateSolidBrush(c.swap_bytes() >> 8);
    FillRect(
        dc,
        &RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        b,
    );
    DeleteObject(b);
}

// --------------------
// 長いアプリ名や出力先が隣の操作欄にはみ出さないよう、末尾を省略して描く。
pub(super) unsafe fn label(dc: HDC, x: i32, y: i32, w: i32, s: &str, c: u32) {
    SetTextColor(dc, c.swap_bytes() >> 8);
    let mut r = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + 22,
    };
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
}

// 実行ファイルのアイコンを共有し、一覧から消えたときに解放する。
pub(super) struct Icon(pub(super) HICON);
impl Drop for Icon {
    // --------------------
    // キャッシュから外れたアイコンのハンドルを一度だけ破棄する。
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                DestroyIcon(self.0);
            }
        }
    }
}

impl Icon {
    // --------------------
    // ネットワーク上のファイルへのアクセスを避け、取得できないときは代替表示に任せる。
    pub(super) unsafe fn load(path: &str) -> Self {
        let mut icon = null_mut();
        if !path.starts_with("\\\\") {
            windows_sys::Win32::UI::Shell::ExtractIconExW(
                wide(path).as_ptr(),
                0,
                &mut icon,
                null_mut(),
                1,
            );
        }
        Self(icon)
    }
}

impl App {
    // --------------------
    // 両モードで同じアイコンを使い、実行ファイルのないシステム音も音符で識別できるようにする。
    pub(super) unsafe fn draw_app_icon(&self, dc: HDC, a: &Row, x: i32, y: i32, size: i32) {
        if let Some(icon) = a
            .path
            .as_ref()
            .and_then(|p| self.icons.get(p))
            .filter(|i| !i.0.is_null())
        {
            DrawIconEx(dc, x, y, icon.0, size, size, 0, null_mut(), DI_NORMAL);
        } else {
            rect(dc, x, y, size, size, 0x32445b);
            let note = if a.pid == 0 { "♫" } else { "♪" };
            label(dc, x + (size - 14) / 2, y + (size - 22) / 2, 22, note, BLUE);
        }
    }
}

// --------------------
// 現在の消音状態を音波と×で区別する。フォントに依存せず、両モードのボタン中央に描く。
pub(super) unsafe fn mute_button(dc: HDC, x: i32, y: i32, w: i32, h: i32, muted: bool) {
    rect(dc, x, y, w, h, if muted { 0x813e40 } else { 0x314158 });
    let cx = x + w / 2;
    let cy = y + h / 2;
    let point = |dx, dy| POINT {
        x: cx + dx,
        y: cy + dy,
    };
    let color = FG.swap_bytes() >> 8;
    let pen = CreatePen(PS_SOLID, 2, color);
    let brush = CreateSolidBrush(color);
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, brush);
    let speaker = [
        point(-10, -3),
        point(-6, -3),
        point(-1, -7),
        point(-1, 7),
        point(-6, 3),
        point(-10, 3),
    ];
    Polygon(dc, speaker.as_ptr(), speaker.len() as i32);
    let stroke = |points: &[POINT]| {
        Polyline(dc, points.as_ptr(), points.len() as i32);
    };
    if muted {
        stroke(&[point(3, -4), point(11, 4)]);
        stroke(&[point(3, 4), point(11, -4)]);
    } else {
        stroke(&[point(3, -3), point(5, -1), point(5, 1), point(3, 3)]);
        stroke(&[
            point(6, -7),
            point(9, -4),
            point(10, 0),
            point(9, 4),
            point(6, 7),
        ]);
    }
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
    DeleteObject(pen);
}

// --------------------
// 2本のメーターと上矢印で左右の復元を示す。実際に変更する値は確認画面に表示する。
pub(super) unsafe fn restore_button(dc: HDC, x: i32, y: i32) {
    rect(dc, x, y, ICON_WIDTH, ACTION_HEIGHT, 0x28374b);
    for left in [x + 6, x + 12] {
        for n in 0..4 {
            rect(dc, left, y + 7 + n * 4, 4, 3, BLUE);
        }
    }
    rect(dc, x + 24, y + 7, 2, 15, BLUE);
    for i in 1..6 {
        rect(dc, x + 24 - i, y + 7 + i, 2, 2, BLUE);
        rect(dc, x + 24 + i, y + 7 + i, 2, 2, BLUE);
    }
}
