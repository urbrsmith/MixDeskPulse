// 現在の表示モードと操作状態に合わせてメイン画面を描画する。

use super::*;

impl App {
    // --------------------
    // オフスクリーンで一画面を組み立て、定期更新のちらつきを防ぐ。
    pub(super) unsafe fn draw(&mut self, h: HWND, target: HDC) {
        let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
        let out = if target.is_null() {
            BeginPaint(h, &mut ps)
        } else {
            target
        };
        let mut r = std::mem::zeroed::<RECT>();
        GetClientRect(h, &mut r);
        let extra = self.extra;
        let columns = tracks(extra);
        let names = columns[0].0 - 265;

        // 描画先と互換性のあるビットマップに全体を描き、最後に一度だけ転送する。
        let dc = CreateCompatibleDC(out);
        let bmp = CreateCompatibleBitmap(out, r.right, r.bottom);
        let old = SelectObject(dc, bmp);
        let font = CreateFontW(
            -15,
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
            wide("Meiryo UI").as_ptr(),
        );
        let prev = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        rect(dc, 0, 0, r.right, r.bottom, BG);
        if desktop::compact() {
            self.mini_draw(dc, r.right);
        } else {
            // タブの件数は検索前の一覧を基準にし、非表示の除外アプリは数えない。
            let counts = [
                self.rows
                    .iter()
                    .filter(|r| self.listed(r) && r.active)
                    .count(),
                self.rows.iter().filter(|r| self.listed(r)).count(),
                self.levels
                    .apps
                    .keys()
                    .filter(|p| self.levels.listed(p))
                    .count(),
            ];
            for (i, title) in [
                tr!("再生中", "Active"),
                tr!("すべて", "All"),
                tr!("個別設定", "Overrides"),
            ]
            .iter()
            .enumerate()
            {
                let x = 12 + i as i32 * 114;
                rect(
                    dc,
                    x,
                    46,
                    110,
                    30,
                    if i == self.tab { 0x214b47 } else { 0x222e40 },
                );
                label(
                    dc,
                    x + 10,
                    50,
                    98,
                    &format!("{title}  {}", counts[i]),
                    if i == self.tab { GREEN } else { DIM },
                );
                if i == self.tab {
                    rect(dc, x, 74, 110, 2, GREEN);
                }
            }

            // 個別設定は全出力で共有するため、出力先の選択欄を説明に置き換える。
            if self.tab == 2 {
                label(
                    dc,
                    365,
                    50,
                    255 + extra,
                    tr!("登録済みを上に表示 ・ 全出力", "Saved first · All outputs"),
                    DIM,
                );
            } else {
                rect(dc, 360, 46, 258 + extra, 30, 0x222e40);
                label(dc, 370, 50, 222 + extra, self.output_title(), FG);
                label(dc, 596 + extra, 50, 20, "▼", DIM);
            }
            rect(dc, 628 + extra, 46, 274, 30, 0x1b2330);
            label(
                dc,
                638 + extra,
                50,
                231,
                if self.query.is_empty() && self.tab == 2 {
                    tr!("アプリ名・パスで検索", "Search by app or path")
                } else if self.query.is_empty() {
                    tr!(
                        "キー入力で検索  /  アプリ・出力先",
                        "Search apps and outputs"
                    )
                } else {
                    &self.query
                },
                if self.query.is_empty() { DIM } else { FG },
            );
            label(dc, 877 + extra, 50, 20, "×", DIM);

            // 個別設定ではセッションの有無に依存しない専用の行を使う。
            if self.tab == 2 {
                self.draw_profiles(dc);
            } else {
                if self.visible.is_empty() {
                    label(
                        dc,
                        28,
                        TOP + 18,
                        840,
                        tr!("該当するセッションがありません。「すべて」を選ぶか、Esc で検索と出力先を解除できます。", "No matching sessions. Select All or press Esc to clear the search and output filter."),
                        DIM
                    );
                }
                label(dc, 199 + names, 86, 55, "PID", DIM);
                for (x, s) in [
                    (16, tr!("アプリ  /  出力先", "App  /  Output")),
                    (columns[0].0, tr!("アプリ音量", "App volume")),
                    (columns[1].0, tr!("左   L", "Left   L")),
                    (columns[2].0, tr!("右   R", "Right   R")),
                    (ACTION_X + 3 + extra, tr!("操作", "Act")),
                ] {
                    label(dc, x, 86, 190, s, DIM);
                }

                // 描画する行だけを切り出し、操作に使う元のセッション番号は保持する。
                for (i, &index) in self
                    .visible
                    .iter()
                    .skip(self.offset)
                    .take(self.page)
                    .enumerate()
                {
                    let a = &self.rows[index];
                    let y = TOP + i as i32 * H;
                    rect(dc, 8, y, r.right - 16, H - 3, 0x1b2330);
                    rect(
                        dc,
                        8,
                        y,
                        3,
                        H - 3,
                        if a.muted {
                            0x914958
                        } else if a.peak > 0. {
                            GREEN
                        } else {
                            0x354359
                        },
                    );

                    self.draw_app_icon(dc, a, 19, y + 14, 32);
                    let app = a.name.strip_suffix(".exe").unwrap_or(&a.name);
                    label(
                        dc,
                        61,
                        y + 5,
                        134 + names,
                        app,
                        if self.protected(a) { GOLD } else { FG },
                    );
                    if self.protected(a) {
                        label(dc, 199 + names, y + 5, 62, tr!("除外中", "Skipped"), GOLD);
                    } else if a.pid != 0 {
                        label(dc, 199 + names, y + 5, 61, &a.pid.to_string(), DIM);
                    }
                    let output = a.output.as_str();
                    label(dc, 61, y + 32, 196 + names, output, DIM);

                    // アプリ音量と左右の列を同じ順で描き、使えないチャンネルは操作対象から外す。
                    for (k, (x, len)) in columns.iter().copied().enumerate() {
                        let v = if k == 0 {
                            a.volume
                        } else if a.channels.len() >= 2 {
                            a.channels[k - 1]
                        } else {
                            label(dc, x, y + 5, len, "—", DIM);
                            continue;
                        };
                        let c = if k == 0 {
                            GREEN
                        } else if v < 0.99999 {
                            GOLD
                        } else {
                            BLUE
                        };
                        if k == 0 {
                            meter::bar(dc, a, x, y + 17, len);
                        } else {
                            let pos = (v * len as f32).round() as i32;
                            rect(dc, x, y + 14, len, 6, 0x3f4d62);
                            rect(dc, x, y + 14, pos, 6, c);
                            rect(dc, x + pos - 3, y + 9, 6, 16, c);
                        }
                        label(dc, x, y + 32, len, &pct(v), c);

                        // 基準音量の目印と選択欄は、現在の音量とは独立して表示する。
                        if k == 0 {
                            let path = a.path.as_deref();
                            let v = self.levels.get(path);
                            let kind = if path.is_some_and(|p| self.levels.apps.contains_key(p)) {
                                tr!("個別", "App")
                            } else {
                                tr!("基準", "Base")
                            };
                            rect(
                                dc,
                                x + ((len * v as i32 + 50) / 100) - 1,
                                y + 5,
                                2,
                                24,
                                GOLD,
                            );
                            rect(dc, x + len - 95, y + 32, 100, 23, 0x28374b);
                            label(dc, x + len - 90, y + 32, 78, &format!("{kind} {v}%"), GOLD);
                            label(dc, x + len - 12, y + 32, 16, "▾", GOLD);
                        }
                    }
                    mute_button(
                        dc,
                        ACTION_X + extra,
                        y + MUTE_TOP,
                        ICON_WIDTH,
                        ACTION_HEIGHT,
                        a.muted,
                    );
                    if a.channels.len() >= 2 {
                        restore_button(dc, ACTION_X + extra, y + RESTORE_TOP);
                    }
                }
            }

            // 絞り込み後の表示範囲と直前の操作結果をフッターに示す。
            let end = (self.offset + self.page).min(self.total());
            label(
                dc,
                16,
                r.bottom - 28,
                150,
                &format!(
                    "{} – {} / {}",
                    (self.offset + 1).min(end),
                    end,
                    self.total()
                ),
                FG,
            );
            label(
                dc,
                164,
                r.bottom - 28,
                740,
                if self.tab == 2 && self.notice.is_empty() {
                    tr!(
                        "基準音量を選んで登録・変更できます。接続なしのアプリも編集できます。",
                        "Set a default for each app, even when it is offline."
                    )
                } else if self.notice.is_empty() {
                    tr!("バー上でホイール ±1%  ·  % をクリックで数値入力  ·  アプリ音量バーをダブルクリックで基準音量に戻す", "Wheel ±1%  ·  Click a percentage to edit  ·  Double-click the app slider to restore its default")
                } else {
                    &self.notice
                },
                DIM,
            );

            // 設定画面では音量一覧を覆い、保存状態を確認しながら変更できるようにする。
            if let Some(state) = &self.settings {
                rect(dc, 0, 0, r.right, r.bottom, BG);

                rect(dc, 12, 54, r.right - 24, 36, 0x1b2330);
                label(dc, 28, 61, 550, "言語 Language", FG);
                rect(dc, 730, 57, 150, 30, 0x314158);
                label(dc, 745, 61, 105, tr!("日本語", "English"), FG);
                label(dc, 855, 61, 20, "▼", DIM);
                rect(dc, 12, 96, r.right - 24, 36, 0x253449);
                label(
                    dc,
                    28,
                    103,
                    680,
                    tr!(
                        "出力ミキサー  /  登録したアプリを一括調整・自動適用から除外",
                        "Output mixers  /  Exclude apps from batch changes and auto-apply"
                    ),
                    FG,
                );
                label(
                    dc,
                    745,
                    103,
                    145,
                    tr!("除外設定  ›", "Exclusions  ›"),
                    GREEN,
                );
                rect(dc, 12, 138, r.right - 24, 108, 0x1b2330);
                label(
                    dc,
                    28,
                    148,
                    570,
                    tr!(
                        "Windows にサインインしたときに MixDesk Pulse を自動起動",
                        "Start MixDesk Pulse when I sign in to Windows"
                    ),
                    FG,
                );
                label(
                    dc,
                    28,
                    170,
                    840,
                    tr!("自動起動時は画面を開かず、タスクトレイに常駐します。アイコンをクリックすると一覧を開けます。", "Starts in the system tray without opening a window. Click the tray icon to open MixDesk Pulse."),
                    DIM
                );
                label(
                    dc,
                    28,
                    192,
                    845,
                    tr!("手動で起動したときは一覧を表示します。音量の自動適用は前回の設定を引き継ぎます。", "Manual launch opens the window. Auto-apply keeps its previous setting."),
                    DIM,
                );
                match state {
                    Ok(s) => {
                        let on = *s == startup::Status::On;
                        rect(dc, 730, 144, 150, 30, if on { 0x214b47 } else { 0x314158 });
                        label(
                            dc,
                            745,
                            148,
                            123,
                            match s {
                                startup::Status::On => tr!("オン   ●  解除する", "On   ●  Disable"),
                                startup::Status::Off => {
                                    tr!("オフ   ○  登録する", "Off   ○  Enable")
                                }
                                startup::Status::Moved => {
                                    tr!("登録先を更新する", "Update shortcut")
                                }
                            },
                            if on { GREEN } else { FG },
                        );
                        if *s == startup::Status::Moved {
                            rect(dc, 730, 214, 150, 30, 0x314158);
                            label(dc, 745, 218, 123, tr!("古い登録を解除", "Remove old"), FG);
                            label(
                                dc,
                                28,
                                218,
                                685,
                                tr!(
                                    "別の場所の MixDesk Pulse が登録されています。",
                                    "MixDesk Pulse is registered at another location."
                                ),
                                GOLD,
                            );
                        }
                    }
                    Err(e) => label(
                        dc,
                        28,
                        218,
                        840,
                        &tf!(
                            "登録状態を確認できません。{e}",
                            "Cannot check startup status: {e}"
                        ),
                        GOLD,
                    ),
                }
            }

            // タスクバーの表示設定は、スタートアップ登録の取得に失敗しても操作できるようにする。
            if self.settings.is_some() {
                rect(dc, 12, 248, r.right - 24, 62, 0x1b2330);
                label(
                    dc,
                    28,
                    256,
                    680,
                    tr!(
                        "ウィンドウを開いている間、タスクバーに MixDesk Pulse を表示する",
                        "Show MixDesk Pulse on the taskbar when the window is open"
                    ),
                    FG,
                );
                label(
                    dc,
                    28,
                    283,
                    850,
                    if self.taskbar_error {
                        tr!("設定を保存できませんでした。", "Could not save settings.")
                    } else {
                        tr!("トレイアイコンは常に使用できます。非表示のときは Alt + Tab の一覧からも外れます。", "The tray icon is always available. Hiding the taskbar button also hides MixDesk Pulse from Alt + Tab.")
                    },
                    if self.taskbar_error { GOLD } else { DIM },
                );
                rect(
                    dc,
                    730,
                    252,
                    150,
                    30,
                    if self.taskbar { 0x214b47 } else { 0x314158 },
                );
                label(
                    dc,
                    745,
                    256,
                    123,
                    if self.taskbar {
                        tr!("オン  ●  非表示に", "On  ●  Hide")
                    } else {
                        tr!("オフ  ○  表示する", "Off  ○  Show")
                    },
                    if self.taskbar { GREEN } else { FG },
                );
                // 最小の高さでも操作欄と重ならないよう、ライセンスは下端に固定する。
                let footer = r.bottom - 30;
                rect(dc, 12, footer - 3, r.right - 24, 1, 0x314158);
                label(
                    dc,
                    28,
                    footer,
                    r.right - 56,
                    "MixDesk Pulse   ·   MIT License   ·   Copyright (c) 2026 urbrsmith",
                    DIM,
                );
            }
        }

        // 除外設定と行内入力は、背面の表示に隠れないよう最後に重ねる。
        if self.editor.open {
            self.draw_rules(dc, r.right, r.bottom);
        }
        header::draw(h, dc, self);
        self.draw_input(h, dc);
        BitBlt(out, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);

        // 描画前のオブジェクトを戻してから、一時的な GDI リソースを解放する。
        SelectObject(dc, prev);
        DeleteObject(font);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        if target.is_null() {
            EndPaint(h, &ps);
        }
    }
}
