// 表示言語は音量設定から独立して保存し、未設定時は Windows のユーザー表示言語に従う。

use super::*;
use std::{cell::Cell, fs, io, path::PathBuf};

thread_local! {
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
}

// --------------------
// ウィンドウとトレイは同じ UI スレッドの言語を使う。
pub(super) fn english() -> bool {
    ENGLISH.get()
}

// --------------------
// テスト実行時には利用者の言語設定を参照しない。
fn file() -> io::Result<PathBuf> {
    #[cfg(test)]
    let dir = startup::test_folder();
    #[cfg(not(test))]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
        .join("MixDesk");
    Ok(dir.join("language.txt"))
}

// --------------------
// 保存した選択を優先し、未設定時だけ LANGID の下位10ビットで日本語を判定する。
fn resolve(saved: Option<&str>, ui_language: u16) -> bool {
    match saved.map(str::trim) {
        Some("ja") => false,
        Some("en") => true,
        _ => ui_language & 0x03ff != 0x11,
    }
}

// --------------------
// 地域やキーボードの設定ではなく、現在のユーザーの Windows 表示言語を参照する。
pub(super) fn load() {
    let saved = file().and_then(fs::read_to_string).ok();
    let ui_language = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    ENGLISH.set(resolve(saved.as_deref(), ui_language));
}

// --------------------
// 日本語以外は英語にし、保存した言語が OS と異なる場合も尊重する。
#[test]
fn defaults_and_overrides() {
    assert!(!resolve(None, 0x0411));
    for lang in [0x0409, 0x0407, 0x040c, 0x0412] {
        assert!(resolve(None, lang));
        assert!(resolve(Some("unknown"), lang));
        assert!(!resolve(Some("ja"), lang));
    }
    assert!(resolve(Some("en\n"), 0x0411));
}

// --------------------
// 書き込み成功時だけ画面を切り替え、次回起動時の言語と一致させる。
pub(super) fn save(en: bool) -> io::Result<()> {
    let path = file()?;
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, if en { "en" } else { "ja" })?;
    ENGLISH.set(en);
    Ok(())
}

// --------------------
// 選択肢は各言語の自称で示し、切り替え後も元に戻せるようにする。
pub(super) unsafe fn choose(h: HWND) -> bool {
    let current = if english() { 2 } else { 1 };
    let id = popup::choose(
        h,
        &[(1, "日本語".into()), (2, "English".into())],
        Some(current),
        false,
    );
    if id == 0 {
        return false;
    }
    if let Err(e) = save(id == 2) {
        dialog::show(
            h,
            "MixDesk Pulse",
            &tf!("保存失敗 {e}", "Save failed: {e}"),
            false,
        );
        return false;
    }
    desktop::refresh_tip(h);
    true
}
