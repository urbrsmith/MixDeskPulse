// 現在のユーザーのスタートアップにある MixDesk Pulse のショートカットだけを管理する。

use std::{
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{System::Com::*, UI::Shell::*},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const ARG: &str = "--tray";
const FILE: &str = "MixDesk Pulse.lnk";
const LEGACY_FILE: &str = "MixDesk.lnk";
const DESCRIPTION: &str = "MixDesk Pulse - tray at sign-in";
const LEGACY_DESCRIPTION: &str = "MixDesk - tray at sign-in";
#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Status {
    Off,
    On,
    Moved,
}

// --------------------
// ユーザーのスタートアップフォルダーだけを使う。
#[cfg(not(test))]
fn folder() -> Result<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, None)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(PathBuf::from(path?))
    }
}

// --------------------
// シェルが返す固定長バッファのうち、最初の終端文字までを比較に使う。
fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&v| v == 0).unwrap_or(buf.len())])
}

// --------------------
// 旧版の登録は同じ場所で管理し、設定を開くだけでは移動・上書きしない。
fn shortcut(dir: &Path) -> Result<PathBuf> {
    let path = dir.join(FILE);
    let legacy = dir.join(LEGACY_FILE);
    if !path.try_exists()? && legacy.try_exists()? {
        return Ok(legacy);
    }
    Ok(path)
}

// --------------------
// ショートカットの引数と説明を照合し、実行ファイルが移動した場合を区別する。
fn inspect(dir: &Path, exe: &Path) -> Result<Status> {
    let path = shortcut(dir)?;
    if !path.try_exists()? {
        return Ok(Status::Off);
    }

    // 他のソフトや手作業で作成した同名ショートカットを保護する。
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        let mut args = [0; 1024];
        let mut desc = [0; 1024];
        let mut target = vec![0; 32768];
        link.GetArguments(&mut args)?;
        link.GetDescription(&mut desc)?;
        link.GetPath(&mut target, null_mut(), SLGP_RAWPATH.0 as u32)?;
        let ours = text(&desc) == DESCRIPTION
            || (path == dir.join(LEGACY_FILE) && text(&desc) == LEGACY_DESCRIPTION);
        if text(&args) != ARG || !ours {
            return Err(tr!(
                "同名の別のショートカットがあります。",
                "A different shortcut has the same name."
            )
            .into());
        }
        Ok(if PathBuf::from(text(&target)) == exe {
            Status::On
        } else {
            Status::Moved
        })
    }
}

// --------------------
// 既存の登録内容を確認して必要な変更だけを行い、処理後の状態を再取得する。
fn update(dir: &Path, exe: &Path, on: bool) -> Result<Status> {
    let path = shortcut(dir)?;
    let state = inspect(dir, exe)?;
    if on && state != Status::On {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from(ARG))?;
            link.SetDescription(&HSTRING::from(DESCRIPTION))?;
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(path.as_os_str()), true)?;
        }
    } else if !on && state != Status::Off {
        fs::remove_file(path)?;
    }
    inspect(dir, exe)
}

// --------------------
// テスト用ショートカットが通常のスタートアップに登録されないよう保存先を分ける。
#[cfg(test)]
pub fn test_folder() -> PathBuf {
    std::env::temp_dir().join(format!("MixDesk UI {}", std::process::id()))
}

// --------------------
// 設定画面を開いただけでは登録内容を変更せず、値の指定時だけ更新する。
pub fn setting(value: Option<bool>) -> Result<Status> {
    #[cfg(test)]
    let dir = test_folder();
    #[cfg(not(test))]
    let dir = folder()?;
    let exe = std::env::current_exe()?;
    match value {
        None => inspect(&dir, &exe),
        Some(on) => update(&dir, &exe, on),
    }
}

// --------------------
// 一時フォルダーで登録・移動検知・解除を試し、無関係な同名ファイルが残ることを確認する。
#[test]
fn shortcut_roundtrip() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
    }
    let dir = std::env::temp_dir().join(format!("MixDesk テスト {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = std::env::current_exe().unwrap();

    // 登録先の変更を模擬し、古いショートカットを識別できることを確認する。
    assert_eq!(inspect(&dir, &exe).unwrap(), Status::Off);
    assert_eq!(update(&dir, &exe, true).unwrap(), Status::On);
    assert_eq!(
        inspect(&dir, &dir.join("other.exe")).unwrap(),
        Status::Moved
    );
    assert_eq!(update(&dir, &exe, false).unwrap(), Status::Off);

    // 旧版からの登録先更新では、同じショートカットを使って重複起動を防ぐ。
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(exe.as_os_str())).unwrap();
        link.SetArguments(&HSTRING::from(ARG)).unwrap();
        link.SetDescription(&HSTRING::from(LEGACY_DESCRIPTION))
            .unwrap();
        link.cast::<IPersistFile>()
            .unwrap()
            .Save(&HSTRING::from(dir.join(LEGACY_FILE).as_os_str()), true)
            .unwrap();
    }
    assert_eq!(inspect(&dir, &exe).unwrap(), Status::On);
    assert_eq!(
        update(&dir, &dir.join("MixDeskPulse.exe"), true).unwrap(),
        Status::On
    );
    assert!(!dir.join(FILE).exists());
    assert_eq!(update(&dir, &exe, false).unwrap(), Status::Off);

    // 同名のファイルを自動起動設定で上書きしないことを確認する。
    fs::write(dir.join(FILE), b"unrelated").unwrap();
    assert!(update(&dir, &exe, true).is_err());
    assert_eq!(fs::read(dir.join(FILE)).unwrap(), b"unrelated");
    fs::remove_file(dir.join(FILE)).unwrap();
    fs::remove_dir(dir).unwrap();
    unsafe {
        CoUninitialize();
    }
}
