// クリック位置と表示モードから操作対象を判定する。

use super::*;

impl App {
    // --------------------
    // ヘッダー、設定、音量行の順にクリックを判定し、編集中はその確定・取り消しを優先する。
    pub(super) unsafe fn down(&mut self, h: HWND, x: i32, y: i32, double: bool) {
        if self.input_click(h, x, y) {
            return;
        }
        if header::command(h, x - self.extra, y) {
            return;
        }

        // 設定画面のクリックを背後の音量バーへ渡さない。
        if let Some(state) = &self.settings {
            if double {
                return;
            }
            if (12..117).contains(&x) && (7..36).contains(&y) {
                if self.editor.open {
                    self.editor = Default::default();
                } else {
                    self.close_settings(h);
                }
            } else if self.editor.open {
                self.rule_click(h, x, y);
            } else if (54..90).contains(&y) && (730..880).contains(&x) {
                if language::choose(h) {
                    self.notice.clear();
                    self.refresh(h);
                }
            } else if (96..132).contains(&y) {
                self.editor.open = true;
            } else if (730..880).contains(&x) && (252..282).contains(&y) {
                self.taskbar_error = desktop::change_taskbar(h, !self.taskbar).is_err();
                if !self.taskbar_error {
                    self.taskbar = !self.taskbar;
                }
                self.layout(h);
            } else if let Ok(s) = state {
                let remove_old = *s == startup::Status::Moved && (214..244).contains(&y);
                if (730..880).contains(&x) && ((144..174).contains(&y) || remove_old) {
                    let enable = !remove_old && *s != startup::Status::On;
                    self.settings = Some(startup::setting(Some(enable)).map_err(|e| e.to_string()));
                }
            }
            InvalidateRect(h, null(), 0);
            return;
        }

        // 保留中の単独クリックを、表示モードや操作対象が変わる前に処理する。
        if !double {
            if let Some((i, at)) = self.pending.take() {
                KillTimer(h, 2);
                self.change(h, i, Volume(self.slider_value(at, 0)), false);
            }
        }
        let button = x - self.extra;
        if !double && (7..36).contains(&y) && (798..830).contains(&button) {
            self.settings = Some(startup::setting(None).map_err(|e| e.to_string()));
            desktop::begin_settings(h);
            self.layout(h);
            return;
        }
        if !double
            && (7..36).contains(&y)
            && if desktop::compact() {
                (730..792).contains(&button)
            } else {
                (355..428).contains(&button)
            }
        {
            self.offset = 0;
            // 出力先は両モードで確認・解除できるため、表示を切り替えても維持する。
            self.query.clear();
            if self.tab == 2 {
                self.tab = 0;
            }
            desktop::toggle(h);
            self.layout(h);
            return;
        }
        if desktop::compact() {
            self.mini_down(h, x, y, double);
            return;
        }

        // 右寄せのボタンは伸縮分を差し引いた座標で判定する。
        if !double && (7..36).contains(&y) {
            let x = x - self.extra;
            if (434..564).contains(&x) {
                self.batch(h);
            }
            if (570..677).contains(&x) {
                self.menu(h, None);
            }

            // 自動適用を有効にするときだけ確認し、設定を保存できた場合に監視状態を切り替える。
            if (683..791).contains(&x) {
                let enable = !self.watch.enabled;
                let prompt = tf!("新しく検出した音量100%のアプリに、基準音量（{}%）を一度だけ適用します。個別設定がある場合はその値を優先します。\n\n起動時や有効にした時点で存在するセッション、除外アプリ、システム音は対象外です。最初の音には間に合わない場合があります。\n\n次回の起動時も有効になります。自動適用をオンにしますか？", "Apply the default ({}%) once to newly detected apps at 100% volume. App overrides take priority.\n\nExisting sessions, excluded apps and system sounds are skipped. The first sound may play before the change.\n\nThis setting persists across restarts. Enable auto-apply?",
                    self.levels.common
                );
                if !enable
                    || dialog::show(
                        h,
                        tr!("基準音量の自動適用", "Auto-apply default volume"),
                        &prompt,
                        true,
                    )
                {
                    let mut next = self.levels.clone();
                    next.auto_apply = enable;
                    match next.save() {
                        Ok(()) => {
                            self.levels = next;
                            self.watch.enabled = enable;
                            self.watch.previous.clear();
                            self.notice = if enable {
                                tr!("自動適用をオンにしました。", "Auto-apply enabled.")
                            } else {
                                tr!("自動適用をオフにしました。", "Auto-apply disabled.")
                            }
                            .into();
                            if enable {
                                self.refresh(h);
                            }
                        }
                        Err(e) => {
                            dialog::show(
                                h,
                                tr!("自動適用", "Auto-apply"),
                                &tf!(
                                    "設定を保存できませんでした。自動適用は変更していません。\n{e}",
                                    "Could not save settings. Auto-apply was not changed.\n{e}"
                                ),
                                false,
                            );
                        }
                    }
                }
                InvalidateRect(h, null(), 0);
            }
        }

        // タブや出力の変更後は、絞り込み結果の先頭から表示する。
        if (46..76).contains(&y) && !double {
            if (12..354).contains(&x) {
                self.tab = ((x - 12) / 114) as usize;
                self.notice.clear();
            }
            if self.tab != 2 && (360..618 + self.extra).contains(&x) {
                self.choose_output(h);
            }
            if (870..902).contains(&(x - self.extra)) {
                self.query.clear();
            }
            self.offset = 0;
            self.layout(h);
        }
        if y < TOP {
            return;
        }
        if self.tab == 2 {
            self.profile_click(h, x, y, double);
            return;
        }

        // スクロール位置を加味して対象を決め、最終行より下の余白は無視する。
        let j = ((y - TOP) / H) as usize;
        let Some(&i) = self.visible.get(self.offset + j) else {
            return;
        };
        if j >= self.page {
            return;
        }
        let dy = (y - TOP) % H;
        let a = &self.rows[i];
        let columns = tracks(self.extra);
        let menu_x = columns[0].0 + columns[0].1 - 95;
        if (menu_x..menu_x + 100).contains(&x) && (32..55).contains(&dy) && !double {
            if a.path.is_some() {
                self.menu(h, Some(i));
            } else {
                self.notice = tr!(
                    "実行ファイルを識別できないため基準音量を使用します。",
                    "Executable unavailable. Using the default volume."
                )
                .into();
                InvalidateRect(h, null(), 0);
            }
        } else if x < columns[0].0 - 10 && double {
            dialog::show(
                h,
                tr!("出力先の詳細", "Output details"),
                &format!(
                    "{}   PID {}\n{}\n{} ch\n{}",
                    a.name,
                    a.pid,
                    a.output,
                    a.channels.len(),
                    a.key.0
                ),
                false,
            );
        } else if (ACTION_X..ACTION_X + ICON_WIDTH).contains(&(x - self.extra)) {
            // ボタン間の余白ではどちらも実行しない。
            if (MUTE_TOP..MUTE_TOP + ACTION_HEIGHT).contains(&dy) {
                self.change(h, i, Mute(!a.muted), false)
            } else if (RESTORE_TOP..RESTORE_TOP + ACTION_HEIGHT).contains(&dy)
                && a.channels.len() >= 2
            {
                // 音量が急に上がり得るため、復元前に現在の左右と維持されるアプリ音量を示す。
                let msg = tf!("{}  (PID {})\n{}\n\n左 {} ・ 右 {} → 両方 100%\nアプリ音量 {} とミュート状態は維持します。\n音が急に大きくなる可能性があります。変更しますか？", "{}  (PID {})\n{}\n\nLeft {} and right {} → both 100%\nApp volume ({}) and mute state will stay the same.\nVolume may increase suddenly. Continue?",
                    a.name,
                    a.pid,
                    a.output,
                    pct(a.channels[0]),
                    pct(a.channels[1]),
                    pct(a.volume)
                );
                if dialog::show(
                    h,
                    tr!("左右の音量を100%に戻す", "Reset both channels to 100%"),
                    &msg,
                    true,
                ) {
                    self.change(h, i, Both, true);
                }
            }
        } else if (32..56).contains(&dy) && !double {
            for (k, (start, _)) in columns.into_iter().enumerate() {
                if (start..start + 68).contains(&x) && (k == 0 || a.channels.len() >= 2) {
                    self.input_level(h, i, k);
                    break;
                }
            }
        } else if (3..31).contains(&dy) {
            for (k, (start, len)) in columns.iter().copied().enumerate() {
                if (start - 3..=start + len + 3).contains(&x) && (k == 0 || a.channels.len() >= 2) {
                    if k == 0 {
                        self.begin_volume(h, i, x, double);
                        break;
                    }
                    self.drag = Some((i, k));
                    SetCapture(h);
                    self.slide(h, x);
                    break;
                }
            }
        }
    }
}

impl App {
    // --------------------
    // 戻るボタンと Esc で同じ表示モードと行配置を復元する。
    pub(super) unsafe fn close_settings(&mut self, h: HWND) {
        self.settings = None;
        desktop::end_settings(h);
        self.layout(h);
    }
}
