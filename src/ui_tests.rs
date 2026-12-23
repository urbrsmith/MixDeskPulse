// スライダーの境界と、一時セッションを使った画面操作を検証する。

use super::*;

// --------------------
// ウィンドウ幅が変わってもスライダーの端と1%刻みの丸めが正しいことを確認する。
#[test]
fn limits() {
    for extra in [0, 1, 127, 550, 1120] {
        let cols = tracks(extra);
        assert_eq!(cols, tracks(0).map(|(x, len)| (x + extra, len)));
        for (i, (x, len)) in cols.iter().enumerate() {
            assert_eq!(level(*x, i, extra), 0.);
            assert_eq!(level(x + len / 2, i, extra), 0.5);
            assert_eq!(level(x + len, i, extra), 1.);
        }
    }
    assert_eq!(level(-576, 0, 0), 0.);
    assert_eq!(level(900, 2, 0), 1.);
    assert_eq!(level(618, 1, 0), 0.5);
    assert_eq!(pct(0.1259), "13%");
    assert_eq!(level(443, 0, 0), 0.57);
}

// --------------------
// 結合テスト専用。列挙タイマーを使わず、テスト用の一行だけを画面に渡す。
#[cfg(test)]
pub(super) unsafe fn exercise_window(row: Row) {
    let name = wide("MixDesk Pulse UI test");
    let inst = GetModuleHandleW(null());
    let class = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(proc_win),
        hInstance: inst,
        lpszClassName: name.as_ptr(),
        ..std::mem::zeroed()
    };
    assert_ne!(RegisterClassW(&class), 0);
    let h = CreateWindowExW(
        0,
        name.as_ptr(),
        name.as_ptr(),
        STYLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        W,
        376,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    assert!(!h.is_null());
    UI.with(|ui| {
        let mut app = ui.borrow_mut();
        app.tab = 1;
        app.levels.apps.insert(row.path.clone().unwrap(), 70);
        app.rows.push(row);
        app.layout(h);
    });
    ShowWindow(h, SW_SHOWNOACTIVATE);
    UpdateWindow(h);
    let send = |m, x: i32| {
        SendMessageW(h, m, 0, ((TOP + 16) * 65536 + x) as isize);
    };

    // 実際のウィンドウにホイール・数値入力を送り、専用セッションの変化だけを確認する。
    let wheel = |x, y, delta: i16| {
        let mut p = POINT { x, y };
        ClientToScreen(h, &mut p);
        SendMessageW(
            h,
            WM_MOUSEWHEEL,
            (delta as u16 as usize) << 16,
            ((p.x as u16 as usize) | ((p.y as u16 as usize) << 16)) as isize,
        );
    };
    let commit_input = |value: usize, button: bool| {
        let edit = GetDlgItem(h, 110);
        assert!(!edit.is_null());
        SetWindowTextW(edit, wide(&value.to_string()).as_ptr());
        if button {
            SendMessageW(h, WM_LBUTTONDOWN, 1, ((TOP + 42) * 65536 + 607) as isize);
        } else {
            SendMessageW(edit, WM_CHAR, 13, 0);
        }
        if value > 100 {
            assert_ne!(IsWindow(edit), 0);
            SendMessageW(edit, WM_CHAR, 27, 0);
        }
        assert!(GetDlgItem(h, 110).is_null());
    };
    let input = |x: i32, y: i32, value: usize| {
        SendMessageW(h, WM_LBUTTONDOWN, 1, (y * 65536 + x) as isize);
        commit_input(value, x == 566);
    };

    // 半目盛りを2回送って1%だけ変わることと、左右が独立していることを確認する。
    wheel(376, TOP + 16, 60);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.5));
    wheel(376, TOP + 16, 60);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.51));
    wheel(576, TOP + 16, -120);
    wheel(736, TOP + 16, -240);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].channels[..2], [0.99, 0.98]));
    input(354, TOP + 42, 37);
    input(354, TOP + 42, 101);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.37));
    input(566, TOP + 42, 100);
    input(726, TOP + 42, 100);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].channels[..2], [1., 1.]));
    send(WM_LBUTTONDOWN, 376);
    send(WM_MOUSEMOVE, 431);
    send(WM_LBUTTONUP, 431);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.5));
    send(WM_LBUTTONDOWN, 504);
    send(WM_LBUTTONUP, 504);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.5));
    send(WM_LBUTTONDBLCLK, 504);
    send(WM_LBUTTONUP, 504);
    send(WM_LBUTTONDOWN, 880);
    send(WM_LBUTTONUP, 880);

    // --------------------
    // 他のウィンドウに入力を送らず、このテストの確認画面だけに応答する。
    unsafe extern "system" fn answer(h: HWND, _: u32, id: usize, _: u32) {
        let dlg = GetLastActivePopup(h);
        if dlg != h && GetWindow(dlg, GW_OWNER) == h {
            KillTimer(h, id);
            if id == IDYES as usize {
                SendMessageW(dlg, WM_COMMAND, 204, 0);
            }
            PostMessageW(
                dlg,
                WM_COMMAND,
                if id == 99 { IDYES as usize } else { id },
                0,
            );
        }
    }
    // 下段は復元確認を開く。キャンセルしても上段で設定したミュートは維持される。
    SetTimer(h, IDNO as usize, 100, Some(answer));
    SendMessageW(h, WM_LBUTTONDOWN, 1, ((TOP + 46) * 65536 + 880) as isize);
    KillTimer(h, IDNO as usize);
    UI.with(|ui| assert!(ui.borrow().rows[0].muted));
    UI.with(|ui| ui.borrow_mut().levels.common = 50);
    for (answer_id, expected) in [(IDNO, 0.7), (IDYES, 0.5), (99, 0.7)] {
        SetTimer(h, answer_id as usize, 100, Some(answer));
        SendMessageW(h, WM_LBUTTONDOWN, 1, 22 * 65536 + 500);
        KillTimer(h, answer_id as usize);
        UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, expected));
    }
    send(WM_LBUTTONDBLCLK, 504);
    UpdateWindow(h);

    // 通常の位置設定には書き込まず、簡易表示でテスト専用セッションを操作する。
    desktop::test_compact(true);
    SetWindowPos(h, null_mut(), 0, 0, 500, 180, SWP_NOMOVE | SWP_NOZORDER);
    // 最小幅でも、クリック前にアプリ名の下の出力先が描かれていることを確認する。
    UI.with(|ui| {
        let screen = GetDC(h);
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 500, 180);
        let old = SelectObject(dc, bitmap);
        // 一時行の表示情報だけをシステム音に合わせ、操作テストの前に元に戻す。
        let mut app = ui.borrow_mut();
        let pid = std::mem::replace(&mut app.rows[0].pid, 0);
        let path = app.rows[0].path.take();
        app.mini_draw(dc, 500);
        app.rows[0].pid = pid;
        app.rows[0].path = path;
        let tile = GetPixel(dc, 16, meter::START + 8);
        let note = (9..31).any(|y| (17..39).any(|x| GetPixel(dc, x, meter::START + y) != tile));
        let background = GetPixel(dc, 44, meter::START + 28);
        let visible =
            (23..36).any(|y| (46..156).any(|x| GetPixel(dc, x, meter::START + y) != background));
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(h, screen);
        assert!(visible);
        assert!(tile != background && note);
    });
    input(397, meter::START + 16, 0);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.));
    wheel(268, meter::START + 16, 120);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.01));
    let compact_click = |msg, x: i32| {
        SendMessageW(h, msg, 0, ((meter::START + 20) * 65536 + x) as isize);
    };
    for expected in [false, true] {
        compact_click(WM_LBUTTONDOWN, 466);
        compact_click(WM_LBUTTONUP, 466);
        UI.with(|ui| assert_eq!(ui.borrow().rows[0].muted, expected));
    }
    compact_click(WM_LBUTTONDOWN, 257);
    compact_click(WM_MOUSEMOVE, 367);
    compact_click(WM_LBUTTONUP, 367);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 1.));
    compact_click(WM_LBUTTONDBLCLK, 279);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.7));
    desktop::test_compact(false);
    SetWindowPos(h, null_mut(), 0, 0, W, 346, SWP_NOMOVE | SWP_NOZORDER);

    // テスト版は一時ディレクトリにのみ登録する。設定の開き直しと解除を確認する。
    let dir = startup::test_folder();
    std::fs::create_dir(&dir).unwrap();

    // 基準音量を変更しても、現在のセッション音量は維持する。
    UI.with(|ui| ui.borrow_mut().input_baseline(h, None));
    commit_input(61, false);
    assert_eq!(baseline::Levels::load().unwrap().common, 61);
    UI.with(|ui| ui.borrow_mut().input_baseline(h, Some(0)));
    commit_input(48, false);
    let path = UI.with(|ui| ui.borrow().rows[0].path.clone().unwrap());
    assert_eq!(baseline::Levels::load().unwrap().apps[&path], 48);
    SendMessageW(h, WM_LBUTTONDOWN, 1, 60 * 65536 + 293);
    UI.with(|ui| ui.borrow_mut().input_profile(h, 0, path.clone()));
    commit_input(0, false);
    assert_eq!(baseline::Levels::load().unwrap().apps[&path], 0);
    SendMessageW(h, WM_LBUTTONDOWN, 1, 60 * 65536 + 170);
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.7));
    for (x, y) in [(814, 22), (790, 159), (50, 24), (814, 22)] {
        SendMessageW(h, WM_LBUTTONDOWN, 1, y * 65536 + x);
    }
    UI.with(|ui| assert_eq!(ui.borrow().settings, Some(Ok(startup::Status::On))));
    SendMessageW(h, WM_LBUTTONDOWN, 1, 159 * 65536 + 790);
    UI.with(|ui| assert_eq!(ui.borrow().settings, Some(Ok(startup::Status::Off))));

    // 専用セッションを除外し、再表示・保存後も一括変更から保護されることを確認。
    let click = |x, y| {
        SendMessageW(h, WM_LBUTTONDOWN, 1, y * 65536isize + x);
    };
    click(750isize, 112isize);
    let path = UI.with(|ui| ui.borrow().rows[0].path.clone().unwrap());
    for ch in std::path::Path::new(&path)
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .chars()
    {
        SendMessageW(h, WM_CHAR, ch as usize, 0);
    }
    click(590, 180);
    UI.with(|ui| {
        let a = ui.borrow();
        assert!(a.editor.open && a.visible.is_empty());
        assert!(a.protected(&a.rows[0]));
    });
    click(770, 70);
    assert!(baseline::Levels::load().unwrap().show_excluded);
    UI.with(|ui| {
        let a = ui.borrow();
        assert_eq!(a.visible.len(), 1);
        SetTimer(h, IDNO as usize, 100, Some(answer));
        assert_eq!(a.confirm_targets(h), None);
        KillTimer(h, IDNO as usize);
        assert_eq!(a.rows[0].volume, 0.7);
    });
    click(835, 260);
    assert!(baseline::Levels::load().unwrap().excluded.is_empty());
    UI.with(|ui| assert_eq!(ui.borrow().rows[0].volume, 0.7));
    // 利用者の設定と分離したフォルダーで言語の初期値・再読込・未知の値を検証する。
    language::load();
    let os_default = language::english();
    language::save(true).unwrap();
    language::load();
    assert_eq!(tr!("言語", "Language"), "Language");
    language::save(false).unwrap();
    language::load();
    assert!(!language::english());
    std::fs::write(dir.join("language.txt"), "unknown").unwrap();
    language::load();
    assert_eq!(language::english(), os_default);
    std::fs::remove_file(dir.join("language.txt")).unwrap();
    std::fs::remove_file(dir.join("levels.txt")).unwrap();
    std::fs::remove_dir(dir).unwrap();
    DestroyWindow(h);
    UI.with(|ui| ui.borrow_mut().rows.clear());
    UnregisterClassW(name.as_ptr(), inst);
}
