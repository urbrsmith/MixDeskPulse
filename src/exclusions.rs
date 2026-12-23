// アプリ本体の除外と一覧への表示を管理する。アプリが追加した出力デバイスは除外しない。

use super::*;
use std::collections::BTreeSet;

// --------------------
// 実行ファイル名単位で管理し、更新でインストール先が変わっても保護する。
fn exe(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

impl baseline::Levels {
    // --------------------
    // 出力デバイスの名前には依存せず、登録した実行ファイル名とだけ照合する。
    pub fn protects(&self, path: &str) -> bool {
        let name = exe(path);
        self.excluded.contains(&name)
    }

    // --------------------
    // 一覧への再表示を許可しても、一括調整や自動適用の除外設定は維持する。
    pub fn listed(&self, path: &str) -> bool {
        self.show_excluded || !self.protects(path)
    }

    // --------------------
    // 除外中のアプリを再表示したときに、通常の行と区別できる名前を返す。
    pub fn title(&self, name: &str) -> String {
        let app = name.strip_suffix(".exe").unwrap_or(name);
        if self.protects(name) {
            tf!("[除外] {app}", "[Excluded] {app}")
        } else {
            app.into()
        }
    }
}
const FIRST: i32 = 244;
const ROW: i32 = 40;
#[derive(Default)]
pub struct Editor {
    pub open: bool,
    offset: usize,
    input: String,
    message: String,
}

impl App {
    // --------------------
    // パスを取得できないセッションでは、取得済みの名前を使って除外を判定する。
    pub(super) fn protected(&self, r: &Row) -> bool {
        self.levels.protects(r.path.as_deref().unwrap_or(&r.name))
    }

    // --------------------
    // 実行中のセッションに対し、除外設定と一覧表示の選択を合わせて判定する。
    pub(super) fn listed(&self, r: &Row) -> bool {
        self.levels.show_excluded || !self.protected(r)
    }

    // --------------------
    // 保存に成功した場合だけ画面に反映し、追加した項目が見える位置へ移動する。
    unsafe fn store_rules(&mut self, h: HWND, next: baseline::Levels) {
        match next.save() {
            Ok(()) => {
                if let Some(added) = next.excluded.difference(&self.levels.excluded).next() {
                    self.editor.offset = next
                        .excluded
                        .iter()
                        .position(|name| name == added)
                        .unwrap_or(0);
                }
                self.levels = next;
                self.editor.input.clear();
                self.editor.message = tr!(
                    "保存しました。現在の音量は変更していません。",
                    "Saved. Current volume unchanged."
                )
                .into();
                self.offset = 0;
                self.layout(h);
            }
            Err(e) => self.editor.message = tf!("保存失敗 {e}", "Save failed: {e}"),
        }
    }

    // --------------------
    // 保存済みの名前を直接使い、未起動のアプリも同じ順序で表示・解除する。
    fn rule_range(&self, height: i32) -> std::ops::Range<usize> {
        let page = ((height - FIRST - 6) / ROW).max(1) as usize;
        let count = self.levels.excluded.len();
        let first = self.editor.offset.min(count.saturating_sub(page));
        first..(first + page).min(count)
    }

    // --------------------
    // 最終ページを越えない範囲で、音量一覧とは独立に除外リストを移動する。
    pub(super) unsafe fn scroll_rules(&mut self, h: HWND, step: isize) {
        let mut r = std::mem::zeroed::<RECT>();
        GetClientRect(h, &mut r);
        self.editor.offset = self.rule_range(r.bottom).start.saturating_add_signed(step);
        self.editor.offset = self.rule_range(r.bottom).start;
        InvalidateRect(h, null(), 0);
    }

    // --------------------
    // 除外の適用範囲と登録済みの名前を示し、未起動のアプリも解除できるようにする。
    pub(super) unsafe fn draw_rules(&self, dc: HDC, width: i32, height: i32) {
        rect(dc, 0, 44, width, height - 44, BG);
        let right = width - 22;
        label(
            dc,
            22,
            60,
            600,
            tr!(
                "出力ミキサー  /  一括調整・自動適用から除外するアプリ",
                "Output mixers  /  Exclude apps from batch changes and auto-apply"
            ),
            GREEN,
        );
        label(
            dc,
            22,
            94,
            width - 44,
            tr!("除外の対象はアプリ本体の音量だけです。アプリが追加した音声デバイスは除外されません。", "Only the app's own volume is excluded. Audio devices it adds are unaffected."),
            FG,
        );
        label(
            dc,
            22,
            118,
            width - 44,
            tr!("そのデバイスを使う他のアプリは引き続き調整できます。除外したアプリを一覧に表示しても除外は有効です。", "Other apps using those devices remain adjustable. Showing excluded apps keeps their exclusions in effect."),
            DIM
        );
        rect(dc, 22, 169, 530, 32, 0x253449);
        if self.editor.input.is_empty() {
            label(
                dc,
                32,
                174,
                510,
                tr!(
                    "実行ファイル名を入力（例  mixer.exe）",
                    "Executable name (e.g. mixer.exe)"
                ),
                DIM,
            );
        } else {
            label(dc, 32, 174, 510, &format!("{}│", self.editor.input), FG);
        }
        for (x, y, w, s) in [
            (
                678,
                55,
                214,
                if self.levels.show_excluded {
                    tr!("音量一覧に表示  オン", "Show excluded: On")
                } else {
                    tr!("音量一覧に表示  オフ", "Show excluded: Off")
                },
            ),
            (565, 169, 110, tr!("追加", "Add")),
            (685, 169, 207, tr!("検出済みから追加 ▼", "Detected apps ▼")),
        ] {
            rect(
                dc,
                x,
                y,
                w,
                32,
                if y == 55 && self.levels.show_excluded {
                    0x214b47
                } else {
                    0x314158
                },
            );
            label(dc, x + 12, y + 5, w - 15, s, FG);
        }

        // 表示件数が画面に収まらないときだけ移動ボタンを出す。
        let range = self.rule_range(height);
        let n = self.levels.excluded.len();
        label(
            dc,
            22,
            211,
            195,
            &tf!("除外中のアプリ  {n} 件", "Excluded apps  {n}"),
            GREEN,
        );
        label(dc, 216, 211, width - 477, &self.editor.message, GOLD);
        if range.len() < n {
            label(
                dc,
                right - 208,
                211,
                100,
                &format!("{}–{} / {n}", range.start + 1, range.end),
                DIM,
            );
            for (x, s, enabled) in [
                (right - 106, tr!("前へ", "Prev"), range.start > 0),
                (right - 51, tr!("次へ", "Next"), range.end < n),
            ] {
                rect(dc, x, 208, 51, 28, 0x253449);
                label(dc, x + 8, 211, 42, s, if enabled { FG } else { DIM });
            }
        }
        if n == 0 {
            label(
                dc,
                22,
                FIRST + 6,
                width - 44,
                tr!("除外中のアプリはありません。", "No excluded apps."),
                DIM,
            );
        }

        // 解除のクリック判定と同じ先頭位置・行高で並べる。
        for (i, name) in self
            .levels
            .excluded
            .iter()
            .skip(range.start)
            .take(range.len())
            .enumerate()
        {
            let y = FIRST + i as i32 * ROW;
            rect(dc, 22, y, width - 44, ROW - 3, 0x1b2330);
            label(dc, 34, y + 7, width - 190, name, FG);
            rect(dc, right - 116, y + 4, 110, 29, 0x41303b);
            label(
                dc,
                right - 94,
                y + 7,
                86,
                tr!("除外解除", "Remove"),
                0xffb7b1,
            );
        }
    }

    // --------------------
    // アプリ検索に文字が混ざらないように、除外設定を編集中のキーをここで処理する。
    pub(super) unsafe fn rule_char(&mut self, h: HWND, w: usize) {
        match w {
            27 => self.editor = Editor::default(),
            8 => {
                self.editor.input.pop();
            }
            13 => self.rule_click(h, 570, 180),
            _ => {
                if let Some(c) = char::from_u32(w as u32).filter(|c| !c.is_control()) {
                    if self.editor.input.len() < 255 {
                        self.editor.input.push(c);
                    }
                }
            }
        }
        InvalidateRect(h, null(), 0);
    }

    // --------------------
    // 追加・解除の候補は設定の複製に反映し、操作の取り消しや入力エラーでは保存しない。
    pub(super) unsafe fn rule_click(&mut self, h: HWND, x: i32, y: i32) {
        let mut next = self.levels.clone();
        let mut r = std::mem::zeroed::<RECT>();
        GetClientRect(h, &mut r);
        let range = self.rule_range(r.bottom);
        let right = r.right - 22;
        if (208..236).contains(&y) && range.len() < next.excluded.len() {
            let page = range.len() as isize;
            if (right - 106..right - 55).contains(&x) {
                self.scroll_rules(h, -page);
            } else if (right - 51..right).contains(&x) {
                self.scroll_rules(h, page);
            }
            return;
        }
        if y >= FIRST && (right - 116..right - 6).contains(&x) {
            let slot = ((y - FIRST) / ROW) as usize;
            if slot >= range.len() || !(4..33).contains(&((y - FIRST) % ROW)) {
                return;
            }
            if let Some(name) = self.levels.excluded.iter().nth(range.start + slot) {
                next.excluded.remove(name);
                self.editor.offset = range.start;
            }
        } else if (678..892).contains(&x) && (55..87).contains(&y) {
            next.show_excluded = !next.show_excluded;
        } else if (565..675).contains(&x) && (169..201).contains(&y) {
            // パスやワイルドカードを受け付けず、ファイル名単位での完全一致に限定する。
            let name = self.editor.input.trim().to_lowercase();
            if name.len() <= 4
                || !name.ends_with(".exe")
                || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
            {
                self.editor.message = tr!(
                    "パスを含めず、末尾が .exe のファイル名を入力してください。",
                    "Enter a file name ending in .exe without a path."
                )
                .into();
                return;
            }
            if next.protects(&name) {
                self.editor.message = tr!("すでに除外されています。", "Already excluded.").into();
                return;
            }
            next.excluded.insert(name);
        } else {
            if !((685..892).contains(&x) && (169..201).contains(&y)) {
                return;
            }

            // 実行中のセッションと保存済みの設定から、未登録の名前を重複なく集める。
            let names: BTreeSet<_> = self
                .rows
                .iter()
                .filter_map(|r| r.path.as_ref())
                .chain(next.apps.keys())
                .filter(|p| !next.protects(p))
                .map(|p| exe(p))
                .collect();
            if names.is_empty() {
                self.editor.message =
                    tr!("該当するアプリがありません。", "No matching apps.").into();
                return;
            }
            let items: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (i + 1, tf!("追加   {n}", "Add   {n}")))
                .collect();
            let id = popup::choose(h, &items, None, false);
            if id <= 0 {
                return;
            }
            let Some(name) = names.iter().nth(id as usize - 1) else {
                return;
            };
            next.excluded.insert(name.clone());
        }
        self.store_rules(h, next);
    }
}
