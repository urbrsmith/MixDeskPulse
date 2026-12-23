// ビルド時にアイコンを生成し、Windows SDK でダイアログ定義と一緒にコンパイルする。

use std::{env, fs, path::PathBuf, process::Command};

// --------------------
// 正規化した座標で丸い角と、音の波形を兼ねた M を描く。
fn sample(x: f32, y: f32) -> Option<[f32; 3]> {
    let u = ((x - 0.5).abs() - 0.265).max(0.);
    let v = ((y - 0.5).abs() - 0.265).max(0.);
    let radius = u.hypot(v);
    if radius > 0.225 {
        return None;
    }
    let glow = (1. - (x - 0.28).hypot(y) * 1.3).max(0.);
    let mut color = [12. + glow * 15., 20. + glow * 39., 42. + glow * 45.];
    if radius > 0.205 {
        color = [48., 75., 105.];
    }

    // 線分までの最短距離で線幅を決め、折れ線の端にも丸みを持たせる。
    let distance = |a: f32, b: f32, c: f32, d: f32| {
        let t = (((x - a) * (c - a) + (y - b) * (d - b)) / ((c - a).powi(2) + (d - b).powi(2)))
            .clamp(0., 1.);
        (x - a - t * (c - a)).hypot(y - b - t * (d - b))
    };
    let points = [
        (0.102, 0.57),
        (0.194, 0.57),
        (0.293, 0.281),
        (0.5, 0.695),
        (0.707, 0.281),
        (0.806, 0.57),
        (0.898, 0.57),
    ];
    for pair in points.windows(2) {
        let ((a, b), (c, d)) = (pair[0], pair[1]);
        if distance(a, b, c, d) < 0.057 {
            let t = ((x - 0.22) / 0.58).clamp(0., 1.);
            color = [52. + 67. * t, 250. - 86. * t, 190. + 65. * t];
        }
    }
    if distance(0.27, 0.774, 0.27, 0.774 + 0.001) < 0.046
        || distance(0.73, 0.774, 0.73, 0.775) < 0.046
    {
        color = [233., 248., 255.];
    }
    Some(color)
}

// --------------------
// 各サイズを独立に描画し、透過付きの Windows アイコンにまとめる。
fn icon() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut data = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let stride = n.div_ceil(32) * 4;
        let mut img = Vec::new();
        for i in [
            40u32,
            n as u32,
            (n * 2) as u32,
            0x00200001,
            0,
            (n * n * 4) as u32,
            0,
            0,
            0,
            0,
        ] {
            img.extend(i.to_le_bytes());
        }

        // 各画素を4×4点でサンプリングし、輪郭の被覆率をアルファ値にする。
        let mut mask = vec![0u8; stride * n];
        for y in (0..n).rev() {
            for x in 0..n {
                let mut sum = [0.; 3];
                let mut count = 0u32;
                for j in 0..4 {
                    for i in 0..4 {
                        if let Some(rgb) = sample(
                            ((4 * x + i) as f32 + 0.5) / (4 * n) as f32,
                            ((4 * y + j) as f32 + 0.5) / (4 * n) as f32,
                        ) {
                            for k in 0..3 {
                                sum[k] += rgb[k]
                            }
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    mask[(n - 1 - y) * stride + x / 8] |= 128 >> (x % 8);
                }
                for value in sum.iter().rev() {
                    img.push((value / count.max(1) as f32) as u8);
                }
                img.push(((count * 255 + 8) / 16) as u8);
            }
        }

        // 画像本体の前に、各サイズのデータ長とファイル先頭からの位置を記録する。
        img.extend(mask);
        data.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        data.extend((img.len() as u32).to_le_bytes());
        data.extend(((6 + 16 * sizes.len() + images.len()) as u32).to_le_bytes());
        images.extend(img);
    }
    data.extend(images);
    data
}

// --------------------
// アイコンとダイアログ定義を Windows リソースとして実行ファイルに埋め込む。
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("MixDeskPulse.ico"), icon()).unwrap();
    // パッケージと Windows の製品バージョンを同じ値から生成する。
    let version = env!("CARGO_PKG_VERSION");
    let resource = include_str!("src/mix.rc")
        .replace(
            "APP_VERSION_NUM",
            &format!("{},0", version.replace(".", ",")),
        )
        .replace("APP_VERSION_STR", &format!("{version:?}"));
    fs::write(out.join("mix.rc"), resource).unwrap();
    println!("cargo:rerun-if-changed=src/mix.rc");

    // 明示された RC を優先し、未指定ならインストール済みの SDK から探す。
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let base = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            fs::read_dir(base)
                .ok()?
                .flatten()
                .map(|d| d.path().join("x64/rc.exe"))
                .filter(|p| p.is_file())
                .max()
        })
        .unwrap_or_else(|| "rc.exe".into());
    assert!(Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "/fo", "mix.res", "mix.rc"])
        .status()
        .expect("Windows SDK rc.exe")
        .success());
    println!("cargo:rustc-link-arg={}", out.join("mix.res").display());
}
