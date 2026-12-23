// Win32 のメッセージを受け取り、入力や描画、定期更新を各処理に振り分ける。

use super::*;

// --------------------
// 確認ダイアログ表示中はタイマーによる行の差し替えを止める。
pub(super) unsafe extern "system" fn proc_win(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_CTLCOLOREDIT {
        let dc = w as HDC;
        SetTextColor(dc, FG.swap_bytes() >> 8);
        SetBkColor(dc, 0x263952u32.swap_bytes() >> 8);
        SetDCBrushColor(dc, 0x263952u32.swap_bytes() >> 8);
        return GetStockObject(DC_BRUSH) as isize;
    }
    if (m == WM_SHOWWINDOW && w == 0) || (m == WM_ACTIVATE && (w & 0xffff) == 0) {
        UI.with(|ui| {
            if let Ok(mut a) = ui.try_borrow_mut() {
                a.finish_input(h, false);
            }
        });
    }

    // 収納中はメーターの描画だけを止め、セッション監視用のタイマーは残す。
    if m == WM_SHOWWINDOW {
        if w == 0 {
            KillTimer(h, 4);
        } else {
            SetTimer(h, 4, 40, None);
        }
    }

    // トレイをクリックした時点で、収納通知より先に非アクティブになる。
    // 標準の非クライアント枠は使わず、アクティブ状態だけを更新する。
    match m {
        WM_NCCALCSIZE | WM_NCPAINT => return 0,
        WM_NCACTIVATE => return DefWindowProcW(h, m, w, -1),
        _ => {}
    }
    if m == WM_NCHITTEST {
        return header::hit(
            h,
            l,
            UI.with(|ui| ui.try_borrow().is_ok_and(|a| a.settings.is_some())),
        );
    }
    if popup::handle(h, m, l) {
        return 1;
    }
    if let Some(v) = desktop::handle(h, m, w, l) {
        return v;
    }
    if m == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }

    // モーダル操作などで再入した場合は、処理中の画面状態を重ねて変更しない。
    let handled = UI.with(|cell| {
        let Ok(mut a) = cell.try_borrow_mut() else {
            return false;
        };
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        match m {
            inline::FINISH if a.input_handle() == l as HWND => a.finish_input(h, w == 13),
            WM_COMMAND if w & 0xffff == 110 && l as HWND == a.input_handle() => {
                InvalidateRect(h, null(), 0);
            }
            WM_MOUSEWHEEL | WM_CHAR | WM_KEYDOWN if a.inline.is_some() => {}
            WM_TIMER if w == 2 => {
                KillTimer(h, 2);
                if let Some((i, x)) = a.pending.take() {
                    let v = a.slider_value(x, 0);
                    a.change(h, i, Volume(v), false);
                }
            }
            WM_TIMER if w == 4 => a.meters(h),
            WM_TIMER if w == 1 => a.refresh(h),
            WM_CHAR if desktop::compact() => {}

            // 最初のクリックで一瞬大音量になるのを避ける。ドラッグは即時反映。
            WM_MOUSEMOVE if a.pressed.is_some() => {
                let (i, start) = a.pressed.unwrap();
                if (x - start).abs() >= GetSystemMetrics(SM_CXDRAG).max(2) {
                    a.pressed = None;
                    a.drag = Some((i, 0));
                    a.slide(h, x);
                }
            }

            WM_SIZE => {
                a.finish_input(h, false);
                if a.pending.take().is_some() {
                    KillTimer(h, 2);
                }
                a.layout(h)
            }
            WM_PAINT => a.draw(h, null_mut()),
            WM_PRINTCLIENT => a.draw(h, w as HDC),

            // 設定画面のキー操作が背後の検索欄や音量一覧に届かないようにする。
            WM_CHAR | WM_KEYDOWN | WM_MOUSEWHEEL if a.settings.is_some() => {
                if m == WM_MOUSEWHEEL && a.editor.open {
                    a.scroll_rules(h, if (w >> 16) as i16 > 0 { -1 } else { 1 });
                } else if m == WM_CHAR && a.editor.open {
                    a.rule_char(h, w);
                } else if m == WM_CHAR && w == 27 {
                    a.close_settings(h);
                    InvalidateRect(h, null(), 0);
                }
            }
            WM_CHAR if a.drag.is_none() && a.pressed.is_none() => {
                match w {
                    8 => {
                        a.query.pop();
                    }
                    27 => {
                        a.query.clear();
                        a.output = None;
                    }
                    _ => {
                        if let Some(ch) = char::from_u32(w as u32).filter(|c| !c.is_control()) {
                            if a.query.len() < 96 {
                                a.query.extend(ch.to_lowercase());
                            }
                        }
                    }
                }
                a.offset = 0;
                a.layout(h);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => a.down(h, x, y, m == WM_LBUTTONDBLCLK),
            WM_MOUSEMOVE if a.drag.is_some() => a.slide(h, x),

            // キャプチャを失ったときは、保留中の押下をクリックとして確定しない。
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if let Some(click) = a.pressed.take() {
                    if m == WM_LBUTTONUP {
                        a.pending = Some(click);
                        SetTimer(h, 2, GetDoubleClickTime() + 20, None);
                    }
                }
                a.drag = None;
                if m == WM_LBUTTONUP {
                    ReleaseCapture();
                }
            }

            // ホイールはバー上の音量操作を優先し、それ以外の場所では一覧を移動する。
            WM_MOUSEWHEEL | WM_KEYDOWN
                if a.drag.is_none() && a.pending.is_none() && a.pressed.is_none() =>
            {
                let step = if m == WM_MOUSEWHEEL {
                    if a.wheel(h, x, y, (w >> 16) as i16 as i32) {
                        return true;
                    }
                    a.wheel_rest = None;
                    if (w >> 16) as i16 > 0 {
                        -3
                    } else {
                        3
                    }
                } else {
                    match w as u16 {
                        VK_UP => -1,
                        VK_DOWN => 1,
                        VK_PRIOR => -(a.page as isize),
                        VK_NEXT => a.page as isize,
                        _ => return false,
                    }
                };
                a.offset = a.offset.saturating_add_signed(step);
                a.layout(h);
            }
            _ => return false,
        }
        true
    });
    if handled {
        0
    } else {
        DefWindowProcW(h, m, w, l)
    }
}
