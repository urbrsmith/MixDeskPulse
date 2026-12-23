// 一括調整の候補と変更先を確定する。音量を書き込むのは確認画面が閉じた後の呼び出し元。

use super::*;

// --------------------
// 休止中とシステム音の条件は独立しており、両方に該当する行には両方の許可が必要。
fn included(active: bool, system: bool, mode: usize) -> bool {
    (!system || mode & 2 != 0) && (active || mode & 1 != 0)
}

// 下位2ビットは対象範囲、ビット2は個別設定を使わず一律に揃える指定。
pub(super) const UNIFORM: usize = 4;

// --------------------
// 確認画面と適用処理で同じ変更先を使うため、調整方式ごとの値をここで決める。
fn target(levels: &baseline::Levels, path: Option<&str>, mode: usize) -> f32 {
    let percent = if mode & UNIFORM != 0 {
        levels.common
    } else {
        levels.get(path)
    };
    percent as f32 / 100.
}

impl App {
    // --------------------
    // 「再生中」の表示条件だけを外し、検索・出力先・個別登録の条件は保つ。
    pub(super) fn matches_scope(&self, r: &Row) -> bool {
        if self.tab == 2 {
            return self.personal(r)
                && r.path
                    .as_ref()
                    .is_some_and(|p| p.to_lowercase().contains(&self.query));
        }
        self.output.as_ref().is_none_or(|o| o == &r.key.0)
            && (self.query.is_empty()
                || format!("{} {} {}", r.name, r.pid, r.output)
                    .to_lowercase()
                    .contains(&self.query))
    }

    // --------------------
    // 確認時点の行と変更先を組にして返す。キャンセルと変更不要の空リストを区別する。
    pub(super) unsafe fn confirm_targets(&self, h: HWND) -> Option<Vec<(usize, f32)>> {
        let candidates: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                !self.protected(r)
                    && (r.system || (r.pid != 0 && r.path.is_some()))
                    && [0, UNIFORM]
                        .iter()
                        .any(|&m| r.volume != target(&self.levels, r.path.as_deref(), m))
                    && self.matches_scope(r)
            })
            .collect();

        // 表示する候補を先に固定し、確認中の切り替えではセッションを再列挙しない。
        let selections: [Vec<usize>; 8] = std::array::from_fn(|mode| {
            candidates
                .iter()
                .filter_map(|&(i, r)| {
                    (included(r.active, r.system, mode)
                        && r.volume != target(&self.levels, r.path.as_deref(), mode))
                    .then_some(i)
                })
                .collect()
        });

        // 音量が上がる件数を含め、選択肢ごとに変更前後を比較できるようにする。
        let messages = std::array::from_fn(|mode| {
            let ids = &selections[mode];
            let n = ids.len();
            let count = |f: fn(&Row) -> bool| ids.iter().filter(|&&i| f(&self.rows[i])).count();
            let idle = count(|r| !r.active);
            let system = count(|r| r.system);
            let dest = |i: usize| target(&self.levels, self.rows[i].path.as_deref(), mode);
            let up = ids
                .iter()
                .filter(|&&i| self.rows[i].volume < dest(i))
                .count();
            let action = if mode & UNIFORM != 0 {
                tf!(
                    "個別設定にかかわらず、すべて {}% に揃えます。",
                    "Set all to {}%, ignoring app overrides.",
                    self.levels.common
                )
            } else {
                tf!(
                    "基準音量 {}% に戻します。個別設定がある場合はその値を優先します。",
                    "Restore the default ({}%) or each app's override.",
                    self.levels.common
                )
            };
            let mut msg = tf!("{action}\n対象 {n} 件（音量上昇 {up} 件）\n再生中 {} 件　休止中 {idle} 件　うちシステム音 {system} 件\n\n", "{action}\n{n} selected ({up} will get louder)\n{} active, {idle} inactive, including {system} system sounds\n\n",
                n - idle
            );
            if n == 0 {
                msg.push_str(tr!(
                    "この条件で変更が必要な音量はありません。\n",
                    "No volume changes needed.\n"
                ));
            }
            for &i in ids.iter().take(8) {
                let r = &self.rows[i];
                let state = if r.active {
                    tr!("再生中", "Active")
                } else {
                    tr!("休止中", "Inactive")
                };
                msg.push_str(&format!(
                    "{state}    {}    {}    {} → {}\n",
                    r.name.chars().take(20).collect::<String>(),
                    r.output.split_whitespace().next().unwrap_or(""),
                    if quantize(r.volume) != r.volume {
                        format!("{:.2}%", r.volume * 100.)
                    } else {
                        pct(r.volume)
                    },
                    pct(dest(i))
                ));
            }
            if n > 8 {
                msg.push_str(&tf!("ほか {} 件\n", "{} more\n", n - 8));
            }
            if n > 0 {
                msg.push_str(tr!(
                    "\n保存済みの基準音量・左右・ミュートは変わりません。適用しますか？",
                    "\nSaved defaults, channels and mute states will stay the same. Apply?"
                ));
            }

            msg
        });

        // 休止中の初期選択はタブに合わせる。システム音は毎回明示的な選択を待つ。
        let prompt = dialog::Batch {
            messages,
            counts: std::array::from_fn(|i| selections[i].len()),
            mode: std::cell::Cell::new(usize::from(self.tab != 0)),
            system: candidates.iter().any(|(_, r)| r.system),
            idle: candidates.iter().any(|(_, r)| !r.active),
        };
        if !dialog::confirm_batch(h, &prompt) {
            return None;
        }
        let mode = prompt.mode.get();
        Some(
            selections[mode]
                .iter()
                .map(|&i| (i, target(&self.levels, self.rows[i].path.as_deref(), mode)))
                .collect(),
        )
    }
}

// --------------------
// 休止中とシステム音の選択を組み合わせ、各条件で対象件数を確かめる。
#[test]
fn scopes() {
    let rows = [
        (true, false),
        (true, true),
        (true, true),
        (false, false),
        (false, true),
    ];
    let counts: [usize; 4] = std::array::from_fn(|mode| {
        rows.iter()
            .filter(|&&(active, system)| included(active, system, mode))
            .count()
    });
    assert_eq!(counts, [1, 2, 3, 5]);
}

// --------------------
// 一律に揃える操作を選んでも、保存済みの個別設定が残ることを確認する。
#[test]
fn individual_and_uniform_targets() {
    let mut levels = baseline::Levels::default();
    levels.apps.insert("test.exe".into(), 45);
    for mode in 0..8 {
        assert_eq!(
            target(&levels, Some("test.exe"), mode),
            if mode & UNIFORM == 0 { 0.45 } else { 0.7 }
        );
        assert_eq!(target(&levels, None, mode), 0.7);
        assert_eq!(target(&levels, Some("other.exe"), mode), 0.7);
    }
    assert_eq!(levels.apps["test.exe"], 45);
}
