// 標準タイトルバーに代わるヘッダーの描画と、移動・サイズ変更・ボタンの領域判定を行う。

use super::*;

// --------------------
// ドラッグ領域とボタンを分離する。リサイズは Windows の標準処理を使う。
pub unsafe fn hit(h: HWND, l: isize, settings: bool) -> isize {
    let mut p = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    ScreenToClient(h, &mut p);
    let mut r = std::mem::zeroed::<RECT>();
    GetClientRect(h, &mut r);
    if IsZoomed(h) == 0 {
        let edge = match (p.x < 6, p.x >= r.right - 6, p.y < 6, p.y >= r.bottom - 6) {
            (true, _, true, _) => HTTOPLEFT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, _, _, _) => HTLEFT,
            (_, true, _, _) => HTRIGHT,
            (_, _, true, _) => HTTOP,
            (_, _, _, true) => HTBOTTOM,
            _ => HTCLIENT,
        };
        if edge != HTCLIENT {
            return edge as isize;
        }
    }
    let right = r.right - W;
    if p.y < 43
        && (if desktop::compact() {
            p.x < r.right - 256 && !compact_output(r.right).contains(&p.x)
        } else if settings {
            p.x >= 120 && p.x < 800 + right
        } else {
            p.x < 355 + right
        })
    {
        HTCAPTION as isize
    } else {
        HTCLIENT as isize
    }
}

// --------------------
// ヘッダー内の各操作を同じ高さで描き、クリック範囲と表示位置を揃える。
unsafe fn key(dc: HDC, x: i32, w: i32, s: &str, color: u32, fill: u32) {
    rect(dc, x, 7, w, 29, 0x51687c);
    rect(dc, x + 1, 8, w - 2, 27, fill);
    let mut r = RECT {
        left: x,
        top: 7,
        right: x + w,
        bottom: 36,
    };
    SetTextColor(dc, color.swap_bytes() >> 8);
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

// --------------------
// 設定・簡易・通常の各画面に応じた操作と、共通のウィンドウ操作を描き分ける。
pub unsafe fn draw(h: HWND, dc: HDC, app: &App) {
    let d = app.extra;
    rect(dc, 0, 0, W + d, 43, 0x293c4f);
    rect(dc, 0, 42, W + d, 1, 0x51687c);
    if app.settings.is_some() {
        key(
            dc,
            12,
            105,
            if app.editor.open {
                tr!("‹  設定に戻る", "‹  Settings")
            } else {
                tr!("‹  一覧に戻る", "‹  Back")
            },
            FG,
            0x203142,
        );
        label(
            dc,
            136,
            10,
            240,
            tr!("MixDesk Pulse   /   設定", "MixDesk Pulse   /   Settings"),
            GREEN,
        );
    } else {
        let logo = GetClassLongPtrW(h, GCLP_HICON) as HICON;
        if !logo.is_null() {
            DrawIconEx(dc, 10, 5, logo, 32, 32, 0, null_mut(), DI_NORMAL);
        }
        let bold = CreateFontW(
            -17,
            0,
            0,
            0,
            800,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        );
        let old = SelectObject(dc, bold);
        rect(dc, 49, 5, 38, 19, GREEN);
        label(dc, 52, 3, 36, "MIX", 0x102333);
        label(dc, 90, 3, 54, "DESK", FG);
        let small = CreateFontW(
            -12,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        );
        SelectObject(dc, small);
        label(dc, 92, 20, 53, concat!("v", env!("CARGO_PKG_VERSION")), DIM);
        let pulse = CreateFontW(
            -14,
            0,
            0,
            0,
            700,
            1,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        );
        SelectObject(dc, pulse);
        label(dc, 51, 19, 42, "Pulse", GREEN);
        SelectObject(dc, old);
        DeleteObject(pulse);
        DeleteObject(small);
        DeleteObject(bold);
        if desktop::compact() {
            let area = compact_output(W + d);
            let width = area.end - area.start;
            let text = if width < 144 && app.output.is_none() {
                tr!("全出力", "All")
            } else {
                app.output_title()
            };
            let color = if app.output.is_some() { GREEN } else { FG };
            key(dc, area.start, width, "", color, 0x203142);
            label(dc, area.start + 7, 10, width - 32, text, color);
            label(dc, area.end - 21, 10, 18, "▼", DIM);
            key(
                dc,
                658 + d,
                66,
                if app.tab == 0 {
                    tr!("再生中", "Active")
                } else {
                    tr!("すべて", "All")
                },
                FG,
                0x203142,
            );
            key(dc, 730 + d, 62, tr!("詳細", "Details"), GREEN, 0x203142);
        } else {
            rect(dc, 141, 8, 1, 27, 0x53697d);
            label(dc, 150, 10, 200 + d, &app.status, FG);
            key(dc, 355 + d, 73, tr!("簡易", "Mini"), GREEN, 0x203142);

            key(
                dc,
                434 + d,
                130,
                tr!("一括調整…", "Batch…"),
                GREEN,
                0x203e43,
            );
            key(dc, 570 + d, 107, "", 0x9fcaff, 0x203142);
            label(
                dc,
                576 + d,
                10,
                78,
                &tf!("基準 {}%", "Base {}%", app.levels.common),
                0x9fcaff,
            );
            label(dc, 659 + d, 10, 16, "▾", 0x9fcaff);

            key(
                dc,
                683 + d,
                108,
                if app.watch.enabled {
                    tr!("自動適用 ON", "Auto On")
                } else {
                    tr!("自動適用 OFF", "Auto Off")
                },
                if app.watch.enabled { GREEN } else { FG },
                0x203142,
            );
        }
    }

    if app.settings.is_none() {
        gear(dc, 798 + d);
    }
    // どの表示モードでも右端の操作位置は変えない。
    key(dc, 836 + d, 32, "−", FG, 0x384f63);
    key(dc, 872 + d, 32, "×", FG, 0x384f63);
}

// --------------------
// 独自ヘッダーの最小化と閉じる操作を、通常のシステムコマンドと同じ経路へ送る。
pub unsafe fn command(h: HWND, x: i32, y: i32) -> bool {
    if !(7..36).contains(&y) {
        return false;
    }
    let cmd = match x {
        836..=867 => SC_MINIMIZE,
        872..=903 => SC_CLOSE,
        _ => return false,
    };
    PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
    true
}

// --------------------
// ロゴと一覧切替の間だけを使い、ウィンドウ移動と出力選択の判定を揃える。
pub(super) fn compact_output(width: i32) -> std::ops::Range<i32> {
    146..width - 262
}

// --------------------
// 最小幅でも出力先の操作領域を確保し、右の切替ボタンに重ねない。
#[test]
fn output_area() {
    for width in [500, 580, 771, 1040] {
        let area = compact_output(width);
        assert!(area.end - area.start >= 92);
        assert_eq!(area.end + 6, width - 256);
    }
}

// --------------------
// フォントや絵文字の種類に左右されないよう8枚歯と中心穴を直接描画する。
unsafe fn gear(dc: HDC, x: i32) {
    key(dc, x, 32, "", FG, 0x384f63);
    let brush = CreateSolidBrush(FG.swap_bytes() >> 8);
    let prev = SelectObject(dc, brush);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let points: [POINT; 32] = std::array::from_fn(|i| {
        let angle = (i as f64 - 0.5) * std::f64::consts::TAU / 32.;
        let radius = if i % 4 < 2 { 11. } else { 8. };
        POINT {
            x: x + 16 + (radius * angle.cos()).round() as i32,
            y: 21 + (radius * angle.sin()).round() as i32,
        }
    });
    Polygon(dc, points.as_ptr(), 32);
    let hole = CreateSolidBrush(0x634f38);
    SelectObject(dc, hole);
    Ellipse(dc, x + 12, 17, x + 21, 26);
    SelectObject(dc, prev);
    SelectObject(dc, pen);
    DeleteObject(brush);
    DeleteObject(hole);
}
