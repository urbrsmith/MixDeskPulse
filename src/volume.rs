// 音量の表示と入力の換算を揃え、対象セッションに変更を反映する。

use super::*;

// --------------------
// 一覧の表示だけを整数の百分率にし、読み取った音量そのものは変えない。
pub(super) fn pct(v: f32) -> String {
    format!("{}%", percent(v))
}

// --------------------
// 表示値と編集開始時の値が一致するよう、音量を同じ規則で丸める。
pub(super) fn percent(v: f32) -> u8 {
    (v.clamp(0., 1.) * 100.).round() as u8
}

// --------------------
// スライダー操作を1%刻みに揃えてから Core Audio の音量範囲に戻す。
pub(super) fn quantize(v: f32) -> f32 {
    percent(v) as f32 / 100.
}

// --------------------
// ウィンドウ幅に応じた各バーの位置から、左右端を含む音量を求める。
pub(super) fn level(x: i32, k: usize, extra: i32) -> f32 {
    let (start, len) = tracks(extra)[k];
    quantize((x - start) as f32 / len as f32)
}

impl App {
    // --------------------
    // Core Audio への書き込みが成功した項目だけを画面に反映する。
    pub(super) unsafe fn change(&mut self, h: HWND, i: usize, c: audio::Change, confirmed: bool) {
        let a = &mut self.rows[i];
        match a.apply(c, confirmed) {
            Ok(()) => {
                self.notice.clear();
                match c {
                    Volume(v) => a.volume = v,
                    Side(j, v) => a.channels[j as usize] = v,
                    Mute(m) => {
                        a.muted = m;
                        if m {
                            a.peak = 0.;
                        }
                    }
                    Both => a.channels[..2].fill(1.),
                }
            }
            Err(e) => {
                self.notice = tf!(
                    "変更できませんでした  {:?}",
                    "Change failed: {:?}",
                    e.code()
                )
            }
        }
        InvalidateRect(h, null(), 0);
    }

    // --------------------
    // 列番号の先頭をアプリ音量とし、残りを左右のチャンネルに対応付ける。
    pub(super) fn current_level(&self, i: usize, k: usize) -> f32 {
        if k == 0 {
            self.rows[i].volume
        } else {
            self.rows[i].channels[k - 1]
        }
    }

    // --------------------
    // ホイール、ドラッグ、数値入力で同じ音量変更の経路を使う。
    pub(super) unsafe fn set_level(&mut self, h: HWND, i: usize, k: usize, v: f32) {
        self.change(
            h,
            i,
            if k == 0 {
                Volume(v)
            } else {
                Side((k - 1) as u32, v)
            },
            false,
        );
    }

    // --------------------
    // ドラッグを開始した行と列を保ち、ポインターが隣の行に移っても対象を変えない。
    pub(super) unsafe fn slide(&mut self, h: HWND, x: i32) {
        if let Some((i, k)) = self.drag {
            self.set_level(h, i, k, self.slider_value(x, k));
        }
    }
}
