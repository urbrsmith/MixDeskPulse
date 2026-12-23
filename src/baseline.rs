// 再起動後も残す基準音量と、起動中だけ保持するセッションの検出履歴を分けて管理する。

use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::PathBuf,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Levels {
    pub auto_apply: bool,
    pub show_excluded: bool,
    pub excluded: std::collections::BTreeSet<String>,
    pub common: u8,
    pub apps: BTreeMap<String, u8>,
}

impl Default for Levels {
    // --------------------
    // 設定ファイルがない初回は基準音量を70%とし、自動適用は明示的な有効化を待つ。
    fn default() -> Self {
        Self {
            auto_apply: false,
            show_excluded: false,
            excluded: Default::default(),
            common: 70,
            apps: BTreeMap::new(),
        }
    }
}

impl Levels {
    // --------------------
    // 実行ファイルの個別設定を優先し、未登録なら全体の基準音量を返す。
    pub fn get(&self, path: Option<&str>) -> u8 {
        path.and_then(|p| self.apps.get(p))
            .copied()
            .unwrap_or(self.common)
    }

    // --------------------
    // テストの保存先をプロセスごとに分離し、普段の設定への書き込みを防ぐ。
    #[cfg(test)]
    fn file() -> io::Result<PathBuf> {
        Ok(crate::startup::test_folder().join("levels.txt"))
    }

    // --------------------
    // 起動したフォルダーに依存しないよう、ユーザーごとのローカル領域に保存する。
    #[cfg(not(test))]
    fn file() -> io::Result<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
                .join("MixDesk")
                .join("levels.txt"),
        )
    }

    // --------------------
    // 先頭行を基準音量として読み、旧形式にないオプションは初期値のまま残す。
    fn parse(s: &str) -> Option<Self> {
        let mut lines = s.lines();
        let common = lines.next()?.parse::<u8>().ok().filter(|v| *v <= 100)?;
        let mut result = Self {
            common,
            ..Default::default()
        };

        // 数値の行は個別設定として読み、名前付きの行は対応するオプションに振り分ける。
        for line in lines {
            let (v, p) = line.split_once('\t')?;
            match v {
                "auto" => result.auto_apply = p.parse().ok()?,
                "show" => result.show_excluded = p.parse().ok()?,
                "exclude" => {
                    result.excluded.insert(p.to_lowercase());
                }
                _ => {
                    result
                        .apps
                        .insert(p.to_owned(), v.parse::<u8>().ok().filter(|v| *v <= 100)?);
                }
            }
        }
        Some(result)
    }

    // --------------------
    // ファイルがない場合だけ初期値を使い、破損や権限不足は呼び出し元に伝える。
    pub fn load() -> io::Result<Self> {
        match fs::read_to_string(Self::file()?) {
            Ok(s) => Self::parse(&s).ok_or(io::ErrorKind::InvalidData.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    // --------------------
    // 個別設定はフルパス、除外設定はファイル名で記録し、読み戻す際の区別を保つ。
    fn encode(&self) -> String {
        let mut s = format!("{}\n", self.common);
        s.push_str(&format!("auto\t{}\n", self.auto_apply));
        s.push_str(&format!("show\t{}\n", self.show_excluded));
        for name in &self.excluded {
            s.push_str(&format!("exclude\t{name}\n"));
        }
        for (p, v) in &self.apps {
            s.push_str(&format!("{v}\t{p}\n"))
        }
        s
    }

    // --------------------
    // 書き込み途中の内容を読み込ませないよう、同じディレクトリの一時ファイルから置き換える。
    pub fn save(&self) -> io::Result<()> {
        let path = Self::file()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, self.encode())?;
        fs::rename(tmp, path)
    }
}

// 有効化時と取得失敗後は、正常な一覧を一度記録してから監視する。
#[derive(Default)]
pub struct Watch {
    pub enabled: bool,
    pub previous: HashSet<String>,
    seen: HashSet<(String, String)>,
}

impl Watch {
    // --------------------
    // 音量判定より先に検出済みと記録し、後から手動で100%に戻したセッションを保護する。
    pub fn first(&mut self, key: &(String, String), path: Option<&str>, volume: f32) -> bool {
        self.enabled
            && self.seen.insert(key.clone())
            && self.previous.contains(&key.0)
            && volume == 1.
            && path.is_some()
    }
}

// --------------------
// 保存と再読み込みを経ても個別設定と基準音量の優先順が変わらないことを確認する。
#[test]
fn preferences() {
    let mut l = Levels::default();
    assert_eq!(l.get(None), 70);
    l.apps.insert("音 楽.exe".into(), 50);
    l.common = 100;
    l.auto_apply = true;
    let saved = Levels::parse(&l.encode()).unwrap();
    assert_eq!(saved, l);
    assert_eq!(saved.get(Some("音 楽.exe")), 50);
    assert_eq!(saved.get(Some("other")), 100);
    assert!(Levels::parse("101").is_none());
}

// --------------------
// 有効化直後や出力の再接続時には、既存の音量を上書きしないことを検証する。
#[test]
fn only_once() {
    let mut w = Watch::default();
    let p = Some("player.exe");
    let key = |id: &str| ("device".to_owned(), id.to_owned());
    assert!(!w.first(&key("old"), p, 1.));
    w.enabled = true;
    assert!(!w.first(&key("old"), p, 1.));
    w.previous.insert("device".into());
    assert!(!w.first(&key("old"), p, 1.));
    assert!(w.first(&key("new"), p, 1.));
    assert!(!w.first(&key("new"), p, 0.35));
    assert!(!w.first(&key("new"), p, 1.));
    assert!(!w.first(&key("manual"), p, 0.5));
    assert!(!w.first(&key("manual"), p, 1.));
    assert!(!w.first(&key("system"), None, 1.));

    // 除外中に観測したセッションは解除後も既存扱い。
    assert!(!w.first(&key("excluded"), None, 1.));
    assert!(!w.first(&key("excluded"), p, 1.));
    w.previous.clear();
    assert!(!w.first(&key("reconnect"), p, 1.));
}

// --------------------
// 旧設定の読み込みと、除外の対象が実行ファイル名の一致だけで決まることを確認する。
#[test]
fn old_settings_and_exclusions() {
    let mut l = Levels::parse("70\n55\tc:\\music.exe\n").unwrap();
    assert!(!l.auto_apply);
    assert_eq!(l.get(Some("c:\\music.exe")), 55);
    assert!(l.listed("VoicemeeterPro_x64.exe"));
    l.excluded.insert("voicemeeterpro_x64.exe".into());
    assert!(!l.listed("VoicemeeterPro_x64.exe"));
    assert!(!l.protects("VoicemeeterPro.exe"));
    l.excluded.remove("voicemeeterpro_x64.exe");
    assert!(l.listed("VoicemeeterPro_x64.exe"));
    assert!(l.listed("Voicemeeter8.exe"));
    assert!(l.listed("C:\\Voicemeeter\\chrome.exe"));
    l.excluded.insert("music.exe".into());
    assert!(!l.listed("D:\\MUSIC.exe"));
    assert!(l.listed("othermusic.exe"));
    l.show_excluded = true;
    let saved = Levels::parse(&l.encode()).unwrap();
    assert_eq!(saved, l);
    assert!(saved.listed("music.exe") && saved.protects("music.exe"));
}
