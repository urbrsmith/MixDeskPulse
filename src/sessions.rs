// 音声セッションを更新し、絞り込みとスクロールに応じて表示する行を決める。

use super::*;

impl App {
    // --------------------
    // 操作中の行を固定し、音声セッションの再取得と新規セッションへの自動適用を行う。
    pub(super) unsafe fn refresh(&mut self, h: HWND) {
        if self.drag.is_some() || self.pending.is_some() || self.pressed.is_some() {
            return;
        }
        match audio::scan() {
            Ok((mut rows, errors, ids)) => {
                let n = ids.len();
                if errors != 0 {
                    self.watch.previous.clear();
                }

                // 検出済みかどうかは出力先とセッションの組で判定し、表示フィルターには依存させない。
                for r in &mut rows {
                    if !r.muted {
                        r.peak = self
                            .rows
                            .iter()
                            .find(|old| old.key == r.key)
                            .map_or(0., |old| old.peak);
                    }
                    if self.watch.first(
                        &r.key,
                        r.path.as_deref().filter(|p| !self.levels.protects(p)),
                        r.volume,
                    ) {
                        let v = self.levels.get(r.path.as_deref());
                        if let Err(e) = r.initial(v as f32 / 100.) {
                            self.notice = tf!(
                                "初期音量の適用失敗 {:?}",
                                "Could not apply default: {:?}",
                                e.code()
                            );
                        }
                    }
                }

                // 一覧をすべて取得できた回だけ出力 ID を記録し、復旧直後の誤適用を防ぐ。
                if self.watch.enabled && errors == 0 {
                    self.watch.previous = ids.into_iter().collect();
                }

                // 初回は再生中を優先し、次回から既存行の順番を維持する。
                rows.sort_by_key(|r| {
                    (
                        self.rows
                            .iter()
                            .position(|old| old.key == r.key)
                            .unwrap_or(usize::MAX),
                        !r.active,
                    )
                });
                self.status = if errors == 0 {
                    tf!(
                        "{n}出力 / {}件",
                        "{n} outputs / {} rows",
                        rows.iter().filter(|r| self.listed(r)).count()
                    )
                } else {
                    tf!(
                        "{n}出力 / {}件 / 失敗{errors}",
                        "{n} out / {} rows / {errors} errors",
                        rows.iter().filter(|r| self.listed(r)).count()
                    )
                };

                // 一覧から消えても、個別設定に残るアプリのアイコンは再利用する。
                self.icons.retain(|p, _| {
                    self.levels.apps.contains_key(p)
                        || rows.iter().any(|r| r.path.as_ref() == Some(p))
                });
                for path in rows.iter().filter_map(|r| r.path.as_ref()) {
                    if !self.icons.contains_key(path) {
                        self.icons.insert(path.clone(), Icon::load(path));
                    }
                }
                self.rows = rows;
            }
            Err(e) => {
                self.watch.previous.clear();
                self.rows.clear();
                self.status = tf!("取得失敗 {:?}", "Read failed: {:?}", e.code())
            }
        }
        self.layout(h);
    }

    // --------------------
    // ウィンドウの寸法と絞り込み条件から、表示行と操作対象の対応を再計算する。
    pub(super) unsafe fn layout(&mut self, h: HWND) {
        let mut r = std::mem::zeroed::<RECT>();
        GetClientRect(h, &mut r);
        self.extra = if desktop::compact() {
            r.right - W
        } else {
            (r.right - W).max(0)
        };
        self.page = if desktop::compact() {
            ((r.bottom - meter::START - 6) / meter::ROW).max(1) as usize
        } else {
            ((r.bottom - TOP - 32) / H).max(1) as usize
        };

        // 絞り込みは表示だけに適用し、操作対象は元の行番号で参照する。
        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| (self.tab != 0 || r.active) && self.listed(r) && self.matches_scope(r))
            .map(|(i, _)| i)
            .collect();
        if self.levels.show_excluded {
            self.visible
                .sort_by_key(|&i| self.levels.protects(&self.rows[i].name));
        }
        if self.tab == 2 {
            self.update_profiles();
        }
        self.offset = self.offset.min(self.total().saturating_sub(self.page));
        self.check_input(h);
        InvalidateRect(h, null(), 0);
    }
}
