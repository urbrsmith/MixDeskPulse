// 音量一覧の数値欄をその場で編集する。確定先は現在の音量と保存する基準音量で異なる。

use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub(super) const FINISH: u32 = WM_APP + 85;
enum Target {
    Volume {
        key: (String, String),
        slot: usize,
        channel: usize,
    },
    Common,
    App {
        slot: usize,
        path: String,
    },
    Profile {
        slot: usize,
        path: String,
    },
}
pub(super) struct Input {
    target: Target,
    x: i32,
    y: i32,
    edit: HWND,
}

// --------------------
// Windows 標準の編集機能（選択、貼り付け、カーソル移動）を生かす。
unsafe extern "system" fn edit_proc(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if m == WM_CHAR && matches!(w, 13 | 27) {
        SendMessageW(GetParent(h), FINISH, w, h as isize);
        return 0;
    }
    DefSubclassProc(h, m, w, l)
}

impl App {
    // --------------------
    // 現在の音量を編集する欄を、表示モードと対象チャンネルに合わせて配置する。
    pub(super) unsafe fn input_level(&mut self, h: HWND, i: usize, k: usize) {
        let Some(slot) = self
            .visible
            .iter()
            .skip(self.offset)
            .position(|&id| id == i)
        else {
            return;
        };
        let (x, y) = if desktop::compact() {
            (
                W + self.extra - 129,
                meter::START + meter::ROW * slot as i32 + 7,
            )
        } else {
            (tracks(self.extra)[k].0, TOP + H * slot as i32 + 31)
        };
        let v = percent(self.current_level(i, k));

        self.begin_input(
            h,
            Target::Volume {
                key: self.rows[i].key.clone(),
                slot,
                channel: k,
            },
            x,
            y,
            v,
        );
    }

    // --------------------
    // 基準音量は保存専用。セッションの音量を操作する経路と分ける。
    pub(super) unsafe fn input_baseline(&mut self, h: HWND, index: Option<usize>) {
        if let Some(i) = index {
            let Some(slot) = self
                .visible
                .iter()
                .skip(self.offset)
                .position(|&id| id == i)
            else {
                return;
            };
            let Some(path) = self.rows[i].path.clone() else {
                return;
            };
            let (x, len) = tracks(self.extra)[0];
            let v = self.levels.get(Some(&path));
            self.begin_input(
                h,
                Target::App { slot, path },
                x + len - 92,
                TOP + H * slot as i32 + 31,
                v,
            );
        } else {
            self.begin_input(h, Target::Common, 575 + self.extra, 9, self.levels.common);
        }
    }

    // --------------------
    // セッションが存在しないアプリでも、保存済みのパスを使って基準音量を編集する。
    pub(super) unsafe fn input_profile(&mut self, h: HWND, slot: usize, path: String) {
        let v = self.levels.get(Some(&path));
        self.begin_input(
            h,
            Target::Profile { slot, path },
            630 + self.extra,
            TOP + H * slot as i32 + 18,
            v,
        );
    }

    // --------------------
    // 既存値を全選択し、最初のキー入力でそのまま置き換えられるようにする。
    unsafe fn begin_input(&mut self, h: HWND, target: Target, x: i32, y: i32, v: u8) {
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide(&v.to_string()).as_ptr(),
            WS_CHILD | ES_CENTER as u32 | ES_NUMBER as u32 | ES_AUTOHSCROLL as u32,
            x + 1,
            y + 3,
            35,
            20,
            h,
            110usize as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if edit.is_null() {
            return;
        }

        // 子ウィンドウを作成できてもキー入力を扱えない場合は、編集を開始しない。
        if SetWindowSubclass(edit, Some(edit_proc), 1, 0) == 0 {
            DestroyWindow(edit);
            return;
        }
        self.inline = Some(Input { target, x, y, edit });
        SendMessageW(
            edit,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            0,
        );
        ShowWindow(edit, SW_SHOW);
        SetFocus(edit);
        SendMessageW(edit, 0xb1, 0, -1); // EM_SETSEL
        InvalidateRect(h, null(), 0);
    }

    // --------------------
    // 同じ表示位置に別のセッションが来たときは決して書き込まない。
    fn input_valid(&self, target: &Target) -> bool {
        let row = |slot| {
            self.visible
                .get(self.offset + slot)
                .and_then(|&i| self.rows.get(i))
        };
        match target {
            Target::Common => true,
            Target::Volume { key, slot, channel } => row(*slot)
                .is_some_and(|r| &r.key == key && (*channel == 0 || r.channels.len() >= 2)),
            Target::App { slot, path } => row(*slot).is_some_and(|r| r.path.as_ref() == Some(path)),
            Target::Profile { slot, path } => self
                .profiles
                .get(self.offset + slot)
                .is_some_and(|p| &p.path == path),
        }
    }

    // --------------------
    // 定期更新で対象が移動・消失した場合は入力を破棄し、別の行への誤適用を防ぐ。
    pub(super) unsafe fn check_input(&mut self, h: HWND) {
        if self
            .inline
            .as_ref()
            .is_some_and(|e| !self.input_valid(&e.target))
        {
            self.finish_input(h, false);
        }
    }

    // --------------------
    // 有効な値を確定したときだけ、実音量の変更と基準音量の保存を振り分ける。
    pub(super) unsafe fn finish_input(&mut self, h: HWND, apply: bool) {
        let Some(e) = self.inline.as_ref() else {
            return;
        };
        let value = read_number(h);
        if apply && value.is_none() {
            SendMessageW(e.edit, 0xb1, 0, -1);
            return;
        }

        // 保存で個別設定の並びが変わる前に入力欄を閉じる。
        let e = self.inline.take().unwrap();
        if GetFocus() == e.edit {
            SetFocus(h);
        }
        DestroyWindow(e.edit);
        InvalidateRect(h, null(), 0);
        if !apply || !self.input_valid(&e.target) {
            return;
        }
        let Some(v) = value else { return };
        match e.target {
            Target::Volume { slot, channel, .. } => self.set_level(
                h,
                self.visible[self.offset + slot],
                channel,
                v as f32 / 100.,
            ),
            Target::Common => {
                let mut next = self.levels.clone();
                next.common = v;
                self.save_levels(h, next);
            }
            Target::App { path, .. } | Target::Profile { path, .. } => {
                let mut next = self.levels.clone();
                next.apps.insert(path, v);
                self.save_levels(h, next);
            }
        }
    }

    // --------------------
    // 確定ボタン以外の欄外クリックは取り消しに使い、背後の操作へは渡さない。
    pub(super) unsafe fn input_click(&mut self, h: HWND, x: i32, y: i32) -> bool {
        let Some(e) = &self.inline else { return false };
        let inside = (e.y..e.y + 25).contains(&y);
        if inside && (e.x..e.x + 37).contains(&x) {
            SetFocus(e.edit);
            return true;
        }
        self.finish_input(h, inside && (e.x + 39..e.x + 78).contains(&x));
        true
    }

    // --------------------
    // 入力できる範囲を外れたときは、下線と確定ボタンの色で知らせる。
    pub(super) unsafe fn draw_input(&self, h: HWND, dc: HDC) {
        let Some(e) = &self.inline else { return };
        let valid = read_number(h).is_some();
        let (x, y) = (e.x, e.y);
        match e.target {
            Target::Common => rect(dc, x - 4, y - 1, 105, 27, 0x203142),
            Target::App { .. } => rect(dc, x - 3, y, 100, 25, 0x28374b),
            Target::Profile { .. } => rect(dc, x - 6, y - 3, 146, 32, 0x28374b),
            _ => {}
        }
        rect(dc, x, y, 37, 25, 0x263952);
        rect(dc, x, y + 23, 37, 2, if valid { GREEN } else { 0xff7878 });
        rect(
            dc,
            x + 39,
            y,
            39,
            25,
            if valid { 0x21534b } else { 0x343745 },
        );
        label(
            dc,
            x + 43,
            y + 1,
            35,
            tr!("確定", "OK"),
            if valid { GREEN } else { DIM },
        );
    }

    // --------------------
    // 子ウィンドウからの通知が、現在の入力欄に対するものかを照合するために使う。
    pub(super) fn input_handle(&self) -> HWND {
        self.inline.as_ref().map_or(null_mut(), |e| e.edit)
    }
}

// --------------------
// 貼り付けた文字も含め、0〜100 の整数だけを音量として受け付ける。
unsafe fn read_number(h: HWND) -> Option<u8> {
    let mut text = [0u16; 16];
    let n = GetDlgItemTextW(h, 110, text.as_mut_ptr(), 16) as usize;
    let s = String::from_utf16_lossy(&text[..n]);
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<u8>().ok().filter(|&v| v <= 100)
}
