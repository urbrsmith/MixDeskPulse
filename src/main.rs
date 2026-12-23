// 起動処理と、各画面から参照するアプリの状態をまとめる。

#![windows_subsystem = "windows"]
// 表示文字列だけを切り替え、機器名や設定ファイルのキーは翻訳しない。
macro_rules! tr {
    ($ja:literal, $en:literal $(,)?) => {
        if crate::language::english() {
            $en
        } else {
            $ja
        }
    };
}

// 両言語の書式と引数をコンパイル時に検査する。
macro_rules! tf {
    ($ja:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if crate::language::english() {
            format!($en $(, $arg)*)
        } else {
            format!($ja $(, $arg)*)
        }
    };
}
mod actions;
mod audio;
mod baseline;
mod batch;
mod desktop;
mod dialog;
mod drawing;
mod exclusions;
mod header;
mod inline;
mod language;
mod meter;
mod mouse;
mod popup;
mod profiles;
mod sessions;
mod startup;
#[cfg(test)]
mod ui_tests;
mod view;
mod volume;
mod window;

use actions::presets;
use audio::{Change::*, Row};
use drawing::*;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
#[cfg(test)]
use ui_tests::exercise_window;
use volume::*;
use window::proc_win;
use windows::Win32::System::Com::*;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const STYLE: u32 = WS_CLIPCHILDREN | WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX;

// --------------------
// Win32 の文字列引数に合わせて、UTF-16 の末尾に終端文字を付ける。
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Default)]
struct App {
    inline: Option<inline::Input>,
    // 高精度ホイールの端数はセッションと列の組ごとに引き継ぐ。
    wheel_rest: Option<((String, String), usize, i32)>,
    editor: exclusions::Editor,
    profiles: Vec<profiles::Profile>,
    taskbar: bool,
    taskbar_error: bool,
    icons: std::collections::HashMap<String, Icon>,
    // 絞り込み後の表示順から rows の添字を引く。スクロール位置はこの配列に対する値。
    visible: Vec<usize>,
    tab: usize,
    query: String,
    output: Option<String>,
    levels: baseline::Levels,
    watch: baseline::Watch,
    // 押下中は pressed、ボタンを離してダブルクリックの判定を待つ間は pending に保持する。
    pending: Option<(usize, i32)>,
    pressed: Option<(usize, i32)>,
    rows: Vec<Row>,
    offset: usize,
    page: usize,
    extra: i32,
    status: String,
    settings: Option<Result<startup::Status, String>>,
    // ドラッグ中は開始時の行と列を固定する。列はアプリ音量、左、右の順。
    drag: Option<(usize, usize)>,
    notice: String,
}

thread_local! {
    static UI: RefCell<App> = RefCell::default();
}

// --------------------
// 二重起動を避け、保存した設定で初回の音声一覧を作ってから監視を始める。
fn main() {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let inst = GetModuleHandleW(null());
        let name = wide("MixDesk Pulse");
        let tray = std::env::args_os().skip(1).any(|arg| arg == startup::ARG);
        if desktop::existing(name.as_ptr(), tray) {
            CoUninitialize();
            return;
        }

        // ダブルクリックで基準音量に戻せるよう、ウィンドウクラスで通知を有効にする。
        let icon = LoadIconW(inst, 1usize as *const u16);
        let class = WNDCLASSW {
            hIcon: icon,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc_win),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        let style = STYLE;
        let r = RECT {
            left: 0,
            top: 0,
            right: W,
            bottom: TOP + H * ((GetSystemMetrics(SM_CYSCREEN) - 250) / H).clamp(3, 10) + 32,
        };
        let taskbar = desktop::load_taskbar();
        let ex = desktop::taskbar_style(taskbar);

        let h = CreateWindowExW(
            ex,
            name.as_ptr(),
            name.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.right - r.left,
            r.bottom - r.top,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );

        // 保存済みの自動適用設定を復元してから、初回の一覧を既存セッションとして記録する。
        if !h.is_null() {
            language::load();
            desktop::start(h);
            UI.with(|cell| {
                let mut a = cell.borrow_mut();
                a.taskbar = taskbar;
                match baseline::Levels::load() {
                    Ok(v) => {
                        a.watch.enabled = v.auto_apply;
                        a.levels = v;
                    }
                    Err(e) => {
                        a.notice = tf!("設定の読み込み失敗 {e}", "Could not load settings: {e}")
                    }
                }
                a.refresh(h);
            });

            // トレイ起動でも監視は開始し、手動起動のときだけウィンドウを開く。
            SetTimer(h, 1, 2000, None);
            if !tray {
                ShowWindow(h, SW_SHOW);
            }
            let mut msg = std::mem::zeroed::<MSG>();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            // COM の終了前に、画面が保持している音声セッションへの参照を解放する。
            UI.with(|a| a.borrow_mut().rows.clear());
        }
        UnregisterClassW(name.as_ptr(), inst);
        CoUninitialize();
    }
}
