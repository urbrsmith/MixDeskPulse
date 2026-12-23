// 基準音量と出力先の選択、設定の保存、一括調整の操作を扱う。

use super::*;

// --------------------
// 全体とアプリ別のメニューで、同じ基準音量の候補を使う。
pub(super) fn presets() -> Vec<(usize, String)> {
    [25, 50, 60, 70, 80, 90, 100]
        .into_iter()
        .map(|v| (v, format!("{v}%")))
        .collect()
}

impl App {
    // --------------------
    // 基準の保存だけでは再生中のセッションを変更しない。
    pub(super) unsafe fn menu(&mut self, h: HWND, index: Option<usize>) {
        let mut items = presets();
        let current = if let Some(i) = index {
            let row = &self.rows[i];
            items.push((
                101,
                tf!(
                    "現在の音量を記憶（約 {:.0}%）",
                    "Use current volume (~{:.0}%)",
                    row.volume * 100.
                ),
            ));
            items.push((102, tr!("個別設定を解除", "Remove override").into()));
            row.path
                .as_ref()
                .and_then(|p| self.levels.apps.get(p))
                .map(|v| *v as usize)
                .unwrap_or(102)
        } else {
            self.levels.common as usize
        };
        items.push((103, tr!("数値入力…", "Enter value…").into()));

        // 数値入力を選んだ場合はここで保存せず、行内の確定操作を待つ。
        let id = popup::choose(h, &items, Some(current), false);
        if id == 103 {
            self.input_baseline(h, index);
            return;
        }
        if id <= 0 {
            return;
        }
        let mut next = self.levels.clone();
        if let Some(i) = index {
            let Some(path) = self.rows[i].path.clone() else {
                return;
            };
            if id == 102 {
                next.apps.remove(&path);
            } else {
                let v = if id == 101 {
                    (self.rows[i].volume * 100.).round() as u8
                } else {
                    id as u8
                };
                next.apps.insert(path, v);
            }
        } else {
            next.common = id as u8;
        }
        self.save_levels(h, next);
    }

    // --------------------
    // 保存失敗時に画面とファイルの設定が食い違わないよう、保存後に表示を更新する。
    pub(super) unsafe fn save_levels(&mut self, h: HWND, next: baseline::Levels) {
        match next.save() {
            Ok(()) => {
                self.levels = next;
                self.layout(h);
                self.notice = tr!(
                    "基準音量を保存しました。現在の音量は変更していません。",
                    "Default saved. Current volume unchanged."
                )
                .into()
            }
            Err(e) => self.notice = tf!("保存失敗 {e}", "Save failed: {e}"),
        }
        InvalidateRect(h, null(), 0);
    }

    // --------------------
    // アプリ名が同じでも別の場所にある実行ファイルの設定は流用しない。
    pub(super) fn personal(&self, r: &Row) -> bool {
        r.path
            .as_ref()
            .is_some_and(|p| self.levels.apps.contains_key(p))
    }

    // --------------------
    // どちらの表示でも選択中の機器 ID から最新の出力番号と名称を引く。
    pub(super) fn output_title(&self) -> &str {
        self.output
            .as_ref()
            .map(|o| {
                self.rows
                    .iter()
                    .find(|r| &r.key.0 == o)
                    .map(|r| r.output.as_str())
                    .unwrap_or(tr!("出力なし", "No output"))
            })
            .unwrap_or(tr!("すべての出力先", "All outputs"))
    }

    // --------------------
    // 出力の番号が変わっても同じ機器 ID で絞り込む。
    pub(super) unsafe fn choose_output(&mut self, h: HWND) {
        let mut choices: Vec<_> = self
            .rows
            .iter()
            .filter(|r| self.listed(r))
            .map(|r| (&r.output, &r.key.0))
            .collect();
        choices.sort();
        choices.dedup();
        let mut items = vec![(1, tr!("すべての出力先", "All outputs").into())];
        let mut current = self.output.is_none().then_some(1);
        for (i, (name, key)) in choices.iter().enumerate() {
            items.push((i + 2, name.to_string()));
            if self.output.as_ref() == Some(*key) {
                current = Some(i + 2);
            }
        }
        let id = popup::choose(h, &items, current, false);
        if id == 1 {
            self.output = None;
        } else if id >= 2 {
            self.output = Some(choices[id as usize - 2].1.clone());
        }
    }

    // --------------------
    // 確認中は一覧の更新を止め、確認時点のセッションだけを処理する。
    pub(super) unsafe fn batch(&mut self, h: HWND) {
        let Some(selected) = self.confirm_targets(h) else {
            return;
        };
        if selected.is_empty() {
            self.notice = tr!(
                "変更対象がありません。除外アプリ、変更先と同じ行、識別不能の行は対象外です。",
                "Nothing to change. Excluded, unidentified and matching sessions are skipped."
            )
            .into();
            InvalidateRect(h, null(), 0);
            return;
        }
        let (mut changed, mut skipped, mut failed) = (0, 0, 0);
        for (i, v) in selected {
            match self.rows[i].set_if_unchanged(v) {
                Ok(true) => changed += 1,
                Ok(false) => skipped += 1,
                Err(_) => failed += 1,
            }
        }
        self.notice = tf!(
            "一括調整   変更 {changed} 件   確認中に変化 {skipped} 件   失敗 {failed} 件",
            "Batch   Changed {changed}   Skipped after changes {skipped}   Failed {failed}"
        );
        InvalidateRect(h, null(), 0);
    }
}
