// 個別設定タブの一覧を実行ファイル単位で作り、起動していないアプリの設定も編集できるようにする。

use super::*;
use std::collections::BTreeMap;

// 音声セッションとは独立に、保存済みのパスと現在利用可能なパスをまとめる。
pub struct Profile {
    pub(super) path: String,
    active: bool,
    count: usize,
}

// --------------------
// 保存にはフルパスを使い、表示と並べ替えには末尾のファイル名を使う。
fn filename(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

// --------------------
// 保存済みと検出済みのアプリをパス単位でまとめ、個別設定のあるものを先に並べる。
fn collect<'a>(
    levels: &baseline::Levels,
    live: impl Iterator<Item = (&'a str, bool)>,
    query: &str,
) -> Vec<Profile> {
    let mut map = BTreeMap::new();
    for path in levels.apps.keys() {
        map.insert(path.as_str(), (0, false));
    }
    for (path, active) in live {
        let e = map.entry(path).or_default();
        e.0 += 1;
        e.1 |= active;
    }
    let mut result: Vec<_> = map
        .into_iter()
        .filter(|(p, _)| levels.listed(p) && p.to_lowercase().contains(query))
        .map(|(p, (count, active))| Profile {
            path: p.to_string(),
            count,
            active,
        })
        .collect();

    // 個別設定の有無を優先し、同じグループ内では除外状態とファイル名で並べる。
    result.sort_by(|a, b| {
        let key = |r: &Profile| !levels.apps.contains_key(&r.path);
        (key(a), levels.protects(&a.path))
            .cmp(&(key(b), levels.protects(&b.path)))
            .then_with(|| filename(&a.path).cmp(filename(&b.path)))
    });
    result
}

impl App {
    // --------------------
    // 音声セッションの更新に合わせて、接続のない登録済みアプリも含む一覧を作り直す。
    pub(super) fn update_profiles(&mut self) {
        self.profiles = collect(
            &self.levels,
            self.rows
                .iter()
                .filter_map(|r| Some((r.path.as_deref()?, r.active))),
            &self.query,
        );
    }

    // --------------------
    // 個別設定タブではセッション数の代わりにアプリ数をスクロール範囲に使う。
    pub(super) fn total(&self) -> usize {
        if self.tab == 2 {
            self.profiles.len()
        } else {
            self.visible.len()
        }
    }

    // --------------------
    // 出力先と音量操作を持たないアプリにも、基準の編集と解除だけを提供する。
    pub(super) unsafe fn draw_profiles(&mut self, dc: HDC) {
        let d = self.extra;
        for (x, s) in [
            (18, tr!("アプリ  /  実行ファイル", "App  /  Executable")),
            (492 + d, tr!("音声の状態", "Audio status")),
            (632 + d, tr!("基準音量", "Default volume")),
            (790 + d, tr!("操作", "Act")),
        ] {
            label(dc, x, 86, 230, s, DIM);
        }
        if self.profiles.is_empty() {
            label(
                dc,
                24,
                TOP + 18,
                850,
                tr!("該当するアプリがありません。検索を解除するか、音声を再生してから登録してください。", "No matching apps. Clear the search or play audio to add one."),
                DIM
            );
        }
        for (i, p) in self
            .profiles
            .iter()
            .skip(self.offset)
            .take(self.page)
            .enumerate()
        {
            let y = TOP + i as i32 * H;
            let value = self.levels.apps.get(&p.path);
            let color = if value.is_some() { GOLD } else { DIM };
            rect(dc, 8, y, W + d - 16, H - 3, 0x1b2330);
            rect(
                dc,
                8,
                y,
                3,
                H - 3,
                if value.is_some() { GOLD } else { 0x354359 },
            );

            // 未起動の登録済みアプリは、セッション一覧にない場合も保存先からアイコンを取得する。
            let icon = self
                .icons
                .entry(p.path.clone())
                .or_insert_with(|| Icon::load(&p.path))
                .0;
            if !icon.is_null() {
                DrawIconEx(dc, 19, y + 14, icon, 32, 32, 0, null_mut(), DI_NORMAL);
            } else {
                rect(dc, 19, y + 14, 32, 32, 0x32445b);
                label(dc, 28, y + 19, 22, "♪", BLUE);
            }
            label(
                dc,
                61,
                y + 5,
                418 + d,
                &self.levels.title(filename(&p.path)),
                FG,
            );
            label(dc, 61, y + 32, 418 + d, &p.path, DIM);
            let state = if p.count == 0 {
                tr!("接続なし", "Offline")
            } else if p.active {
                tr!("再生中", "Active")
            } else {
                tr!("休止中", "Inactive")
            };
            label(
                dc,
                492 + d,
                y + 18,
                128,
                state,
                if p.active { GREEN } else { DIM },
            );
            rect(dc, 624 + d, y + 15, 146, 32, 0x28374b);
            let text = match value {
                Some(v) => tf!("個別  {v}%", "App  {v}%"),
                None => tf!("基準  {}%", "Base  {}%", self.levels.common),
            };
            label(dc, 635 + d, y + 20, 102, &text, color);
            label(dc, 748 + d, y + 20, 19, "▾", color);
            if value.is_some() {
                rect(dc, 783 + d, y + 15, 115, 32, 0x314158);
                label(dc, 798 + d, y + 20, 96, tr!("設定を解除", "Remove"), FG);
            }
        }
    }

    // --------------------
    // 選択したパスだけを編集し、個別設定を解除しても現在の音量は維持する。
    pub(super) unsafe fn profile_click(&mut self, h: HWND, x: i32, y: i32, double: bool) {
        let j = ((y - TOP) / H) as usize;
        if j >= self.page {
            return;
        }
        let Some(p) = self.profiles.get(self.offset + j) else {
            return;
        };
        let path = p.path.clone();
        let x = x - self.extra;
        if double {
            if x < 480 {
                dialog::show(h, tr!("実行ファイル", "Executable"), &path, false);
            }
            return;
        }
        if !(15..47).contains(&((y - TOP) % H)) {
            return;
        }

        // 接続のないアプリも実行ファイルのパスで編集し、保存後の並べ替えに備える。
        let mut next = self.levels.clone();
        let current = next.apps.get(&path).copied();
        if (624..770).contains(&x) {
            let mut items = presets();
            if let Some(v) = current {
                if v > 0 && !items.iter().any(|(id, _)| *id == v as usize) {
                    items.push((v as usize, format!("{v}%")));
                    items.sort_by_key(|item| item.0);
                }
            }
            items.push((103, tr!("数値入力…", "Enter value…").into()));
            let id = popup::choose(h, &items, current.map(usize::from), false);
            if id <= 0 {
                return;
            }
            if id == 103 {
                self.input_profile(h, j, path);
                return;
            }
            next.apps.insert(path, id as u8);
        } else if (783..898).contains(&x) && current.is_some() {
            next.apps.remove(&path);
        } else {
            return;
        }
        self.save_levels(h, next);
    }
}

// --------------------
// 登録済みの優先表示、同じパスの集約、検索と登録解除の結果を検証する。
#[test]
fn stored_apps_first() {
    let mut levels = baseline::Levels::default();
    levels.apps.insert("z.exe".into(), 50);
    levels.apps.insert("b.exe".into(), 80);
    let live = [("a.exe", true), ("b.exe", false), ("b.exe", true)];
    let rows = collect(&levels, live.into_iter(), "");
    assert_eq!(
        rows.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
        ["b.exe", "z.exe", "a.exe"]
    );
    assert!(rows[0].active && rows[0].count == 2);
    assert_eq!(rows[1].count, 0);
    assert_eq!(collect(&levels, live.into_iter(), "z").len(), 1);
    levels.apps.remove("z.exe");
    assert_eq!(collect(&levels, live.into_iter(), "").len(), 2);
}
