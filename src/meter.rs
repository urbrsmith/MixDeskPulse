// 音声ピークと設定音量を同じバーに描き、簡易表示とホイールの入力を処理する。

use super::*;
pub const START: i32 = 48;
pub const ROW: i32 = 42;

// --------------------
// 簡易表示は最小幅でのバーの長さを固定し、余った幅をすべて名前と出力先に使う。
fn compact_bar(width: i32) -> (i32, i32) {
    const LENGTH: i32 = 133;
    (width - 133 - LENGTH, LENGTH)
}

// --------------------
// -60 dBFS から 0 dBFS までを表示し、小さな音にも反応させる。
fn signal(v: f32) -> f32 {
    if v <= 0.001 || !v.is_finite() {
        0.
    } else {
        (1. + v.log10() / 3.).clamp(0., 1.)
    }
}

// --------------------
// 短いピークを見つけやすくするため、立ち上がりは即時、下降は段階的に反映する。
fn decay(previous: f32, input: f32) -> f32 {
    signal(input).max(previous - 0.075).max(0.)
}

// --------------------
// 音声レベルが残っていても、ミュートの表示を優先する。
fn color(a: &Row) -> u32 {
    if a.muted {
        0x914958
    } else if a.peak > 0. {
        GREEN
    } else {
        0x354359
    }
}

// --------------------
// 下地の細線とつまみは設定音量、上の帯は実測ピーク。両者の目盛りは独立。
pub unsafe fn bar(dc: HDC, a: &Row, x: i32, y: i32, len: i32) {
    let pos = (a.volume * len as f32).round() as i32;
    rect(dc, x, y - 7, len, 14, 0x101923);
    let end = (a.peak * len as f32).round() as i32;
    let mut left = 0;
    for (percent, c) in [(76, 0x4befac), (93, 0xffc659), (100, 0xff7169)] {
        let right = end.min(len * percent / 100);
        if right > left {
            rect(dc, x + left, y - 7, right - left, 9, c);
        }
        left = right;
    }
    rect(dc, x, y + 4, len, 3, 0x43556a);
    rect(dc, x, y + 4, pos, 3, if a.muted { DIM } else { BLUE });
    rect(dc, x + pos - 2, y - 9, 4, 19, FG);
}

impl App {
    // --------------------
    // 通常・簡易のどちらでも、描画に用いた幅から1%刻みの音量を計算する。
    pub(super) fn slider_value(&self, x: i32, k: usize) -> f32 {
        if desktop::compact() {
            let (left, len) = compact_bar(W + self.extra);
            quantize((x - left) as f32 / len.max(1) as f32)
        } else {
            level(x, k, self.extra)
        }
    }

    // --------------------
    // 表示中の行だけを更新する。トレイ収納時はタイマー自体を停止する。
    pub(super) unsafe fn meters(&mut self, h: HWND) {
        if self.settings.is_some() || self.tab == 2 || IsWindowVisible(h) == 0 {
            return;
        }
        let mini = desktop::compact();
        let (x, len) = if mini {
            compact_bar(W + self.extra)
        } else {
            tracks(self.extra)[0]
        };
        let dc = GetDC(h);
        if dc.is_null() {
            return;
        }

        // 画面全体を再描画せず、各行のメーターに必要な領域だけを使い回す。
        let back = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, len + 6, 26);
        let old = SelectObject(back, bmp);
        for (j, &i) in self
            .visible
            .iter()
            .skip(self.offset)
            .take(self.page)
            .enumerate()
        {
            let a = &mut self.rows[i];
            let sample = if a.muted {
                0.
            } else {
                a.sample().unwrap_or(0.)
            };
            let before = a.peak;
            a.peak = if a.muted { 0. } else { decay(before, sample) };
            if (a.peak * len as f32).round() == (before * len as f32).round()
                && (a.peak > 0.) == (before > 0.)
            {
                continue;
            }
            let (y, height, center) = if mini {
                (START + j as i32 * ROW, ROW, 19)
            } else {
                (TOP + j as i32 * H, H, 17)
            };
            rect(back, 0, 0, len + 6, 26, 0x1b2330);
            bar(back, a, 3, 12, len);
            if !mini {
                let v = self.levels.get(a.path.as_deref());
                rect(back, 2 + (len * v as i32 + 50) / 100, 0, 2, 24, GOLD);
            }
            BitBlt(dc, x - 3, y + center - 12, len + 6, 26, back, 0, 0, SRCCOPY);
            rect(dc, 8, y, 3, height - 3, color(a));
        }
        SelectObject(back, old);
        DeleteObject(bmp);
        DeleteDC(back);
        ReleaseDC(h, dc);
    }

    // --------------------
    // 行高と音量バーの位置を保ち、アプリ名の下に出力先を表示する。
    pub(super) unsafe fn mini_draw(&self, dc: HDC, width: i32) {
        if self.visible.is_empty() {
            label(
                dc,
                18,
                START + 10,
                width - 34,
                match (self.output.is_some(), self.tab) {
                    (true, 0) => tr!(
                        "この出力先で再生中のアプリはありません。「再生中」で切替。",
                        "Nothing playing on this output. Click Active to show all."
                    ),
                    (true, _) => tr!(
                        "この出力先にアプリはありません。出力先を変更してください。",
                        "No apps on this output. Choose another output."
                    ),
                    _ => tr!(
                        "再生中のアプリがありません。「再生中」を押すと全件表示します。",
                        "Nothing playing. Click Active to show all apps."
                    ),
                },
                DIM,
            );
        }
        let (x, len) = compact_bar(width);
        let small = CreateFontW(
            -13,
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
            wide("Meiryo UI").as_ptr(),
        );
        for (j, &i) in self
            .visible
            .iter()
            .skip(self.offset)
            .take(self.page)
            .enumerate()
        {
            let a = &self.rows[i];
            let y = START + j as i32 * ROW;
            rect(dc, 8, y, width - 16, ROW - 3, 0x1b2330);
            rect(dc, 8, y, 3, ROW - 3, color(a));
            self.draw_app_icon(dc, a, 16, y + 8, 24);
            label(dc, 46, y - 1, x - 56, &self.levels.title(&a.name), FG);
            let original = SelectObject(dc, small);
            label(dc, 46, y + 18, x - 56, &a.output, DIM);
            SelectObject(dc, original);
            bar(dc, a, x, y + 19, len);
            label(dc, width - 123, y + 8, 72, &pct(a.volume), BLUE);
            mute_button(dc, width - 51, y + 5, ICON_WIDTH, 29, a.muted);
        }
        DeleteObject(small);
    }

    // --------------------
    // 簡易表示の配置に合わせ、一覧の切り替えと音量・ミュート操作を判定する。
    pub(super) unsafe fn mini_down(&mut self, h: HWND, x: i32, y: i32, double: bool) {
        let width = W + self.extra;
        if !double && (7..36).contains(&y) && header::compact_output(width).contains(&x) {
            let previous = self.output.clone();
            self.choose_output(h);
            if previous != self.output {
                self.offset = 0;
                self.layout(h);
            }
            return;
        }
        if (7..36).contains(&y) && (658..724).contains(&(x - self.extra)) && !double {
            self.tab = if self.tab == 0 { 1 } else { 0 };
            self.offset = 0;
            self.layout(h);
            return;
        }
        if y < START {
            return;
        }
        let j = ((y - START) / ROW) as usize;
        if j >= self.page {
            return;
        }
        let Some(&i) = self.visible.get(self.offset + j) else {
            return;
        };
        let dy = (y - START) % ROW;
        let (start, len) = compact_bar(width);
        if (width - 51..width - 15).contains(&x) && (5..34).contains(&dy) && !double {
            self.change(h, i, Mute(!self.rows[i].muted), false);
        } else if (width - 123..width - 51).contains(&x) && (5..34).contains(&dy) && !double {
            self.input_level(h, i, 0);
        } else if (start - 3..=start + len + 3).contains(&x) && (4..35).contains(&dy) {
            self.begin_volume(h, i, x, double);
        }
    }

    // --------------------
    // ダブルクリックで基準音量に戻す際に、最初のクリック位置の音量を適用しない。
    pub(super) unsafe fn begin_volume(&mut self, h: HWND, i: usize, x: i32, double: bool) {
        if double {
            KillTimer(h, 2);
            self.pending = None;
            let v = self.levels.get(self.rows[i].path.as_deref());
            self.change(h, i, Volume(v as f32 / 100.), false);
        } else {
            self.pressed = Some((i, x));
            SetCapture(h);
        }
    }
}

// --------------------
// 微小な信号の表示、ピークの減衰、最小幅でのバーの操作領域を検証する。
#[test]
fn dynamics() {
    assert_eq!(signal(0.), 0.);
    assert_eq!(signal(1.), 1.);
    assert!((signal(0.01) - 1. / 3.).abs() < 0.001);
    let mut v = decay(0., 0.1);
    assert!(v > 0.6);
    for _ in 0..14 {
        v = decay(v, 0.);
    }
    assert_eq!(v, 0.);
    assert!(compact_bar(500).1 > 100);
}

impl App {
    // --------------------
    // ホイール座標は画面座標。バーから外れた場合は一覧のスクロールに戻す。
    pub(super) unsafe fn wheel(&mut self, h: HWND, x: i32, y: i32, delta: i32) -> bool {
        let mut p = POINT { x, y };
        if self.tab == 2 || ScreenToClient(h, &mut p) == 0 {
            return false;
        }
        let mini = desktop::compact();
        let (top, height) = if mini { (START, ROW) } else { (TOP, H) };
        if p.y < top {
            return false;
        }
        let j = ((p.y - top) / height) as usize;

        // 簡易表示と通常表示で異なる行高を使い、実際に見えている行だけを対象にする。
        let Some(&i) = self.visible.get(self.offset + j).filter(|_| j < self.page) else {
            return false;
        };
        let dy = (p.y - top) % height;
        let hit = |(x, len): (i32, i32)| (x - 3..=x + len + 3).contains(&p.x);
        let k = if mini {
            if !(4..35).contains(&dy) || !hit(compact_bar(W + self.extra)) {
                return false;
            }
            0
        } else {
            if !(3..31).contains(&dy) {
                return false;
            }
            let Some(k) = tracks(self.extra).into_iter().position(hit) else {
                return false;
            };
            if k != 0 && self.rows[i].channels.len() < 2 {
                return false;
            }
            k
        };

        // 高精度ホイールの端数は同一セッション・同一バーだけで積算する。
        let row = &self.rows[i];
        let mut total = delta;
        if let Some((key, col, rest)) = self.wheel_rest.take() {
            if key == row.key && col == k {
                total += rest;
            }
        }
        if total % 120 != 0 {
            self.wheel_rest = Some((row.key.clone(), k, total % 120));
        }
        let steps = total / 120;
        if steps != 0 {
            let v = (percent(self.current_level(i, k)) as i32 + steps).clamp(0, 100);
            self.set_level(h, i, k, v as f32 / 100.);
        }
        true
    }
}

// --------------------
// 最小幅での操作範囲を維持し、広げた分だけ名前と出力先の欄が伸びることを確認する。
#[test]
fn compact_layout() {
    for width in [500, 580, 914, 1600] {
        let (left, length) = compact_bar(width);
        assert_eq!(length, 133);
        assert_eq!(left, 234 + (width - 500));
        assert_eq!(left + length, width - 133);
    }
}
