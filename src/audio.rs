// Windows Core Audio の再生セッションを扱う。出力デバイス全体の音量は操作しない。

use std::ptr::null;
use windows::{
    core::{Interface, Result, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName, Media::Audio::*, System::Com::*,
    },
};
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};

pub struct Row {
    // 出力 ID とセッションのインスタンス ID。PID や画面上の出力番号の再利用に影響されない。
    pub key: (String, String),
    pub output: String,
    pub path: Option<String>,
    pub name: String,
    pub pid: u32,
    pub system: bool,
    pub active: bool,
    // Core Audio の 0〜1 の値を保持し、表示用の丸めは描画側で行う。
    pub volume: f32,
    pub muted: bool,
    pub channels: Vec<f32>,
    meter: Option<Endpoints::IAudioMeterInformation>,
    pub peak: f32,
    simple: ISimpleAudioVolume,
    sides: Option<IChannelAudioVolume>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Volume(f32),
    Mute(bool),
    Side(u32, f32),
    Both,
}

// --------------------
// 確認を経ていない左右の復元や、音量範囲・チャンネル数に合わない操作を拒否する。
pub fn command(change: Change, confirmed: bool, n: usize) -> Option<Change> {
    match change {
        Change::Both if !confirmed || n < 2 => None,
        Change::Side(i, _) if n < 2 || i > 1 => None,
        Change::Volume(v) | Change::Side(_, v) if !(0.0..=1.0).contains(&v) => None,
        _ => Some(change),
    }
}

// セッション単位で操作し、左右の復元時には他のチャンネルを維持する。
impl Row {
    // --------------------
    // 出力機器全体ではなく、この音声セッションのピークだけを取得する。
    pub unsafe fn sample(&self) -> Option<f32> {
        self.meter
            .as_ref()?
            .GetPeakValue()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0., 1.))
    }

    // --------------------
    // 確認待ちに他のミキサーが変更した値は上書きしない。
    pub unsafe fn set_if_unchanged(&mut self, v: f32) -> Result<bool> {
        let now = self.simple.GetMasterVolume()?;
        if now != self.volume {
            self.volume = now;
            return Ok(false);
        }
        self.apply(Change::Volume(v), false)?;
        self.volume = self.simple.GetMasterVolume()?;
        Ok(true)
    }

    // --------------------
    // 取得後に別のミキサーで変更された値も保護する。
    pub unsafe fn initial(&mut self, v: f32) -> Result<()> {
        if self.simple.GetMasterVolume()? == 1. && v < 1. {
            self.apply(Change::Volume(v), false)?;
            self.volume = self.simple.GetMasterVolume()?;
        }
        Ok(())
    }

    // --------------------
    // 操作対象のインターフェイスだけに書き込み、ミュートと各音量を独立に保つ。
    pub unsafe fn apply(&self, c: Change, confirmed: bool) -> Result<()> {
        if let Some(action) = command(c, confirmed, self.channels.len()) {
            match action {
                Change::Volume(v) => self.simple.SetMasterVolume(v, null())?,
                Change::Mute(m) => self.simple.SetMute(m, null())?,
                Change::Side(i, v) => {
                    self.sides
                        .as_ref()
                        .unwrap()
                        .SetChannelVolume(i, v, null())?
                }
                Change::Both => {
                    // 全チャンネルを読み戻してから左右だけを書き換え、他の値を保つ。
                    let a = self.sides.as_ref().unwrap();
                    let mut values = vec![0.; a.GetChannelCount()? as usize];
                    a.GetAllVolumes(&mut values)?;
                    if restore(&mut values) {
                        a.SetAllVolumes(&values, null())?;
                    }
                }
            }
        }
        Ok(())
    }
}

// --------------------
// 先頭の左右だけを最大に戻し、サラウンドなど後続のチャンネルは維持する。
fn restore(values: &mut [f32]) -> bool {
    if values.len() < 2 {
        return false;
    }
    values[..2].fill(1.);
    true
}

// --------------------
// COM が返した文字列の所有権をここで解放する。
unsafe fn take(p: PWSTR) -> Result<String> {
    let s = p.to_string();
    CoTaskMemFree(Some(p.0.cast()));
    Ok(s?)
}

// --------------------
// 個別設定を実行ファイルに結び付けるため、最小限の照会権限でパスを取得する。
unsafe fn process(pid: u32) -> Option<String> {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return None;
    }
    let mut buf = [0u16; 32768];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(h);
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

// --------------------
// 休止中のセッションも表示し、期限切れだけを除外する。
unsafe fn row(s: IAudioSessionControl, id: &str, output: &str) -> Result<Option<Row>> {
    let state = s.GetState()?;
    if state == AudioSessionStateExpired {
        return Ok(None);
    }
    let ctl: IAudioSessionControl2 = s.cast()?;
    let pid = ctl.GetProcessId()?;
    let simple: ISimpleAudioVolume = s.cast()?;

    // チャンネル制御に非対応でも、アプリ音量とミュートは利用できるようにする。
    let sides = s.cast::<IChannelAudioVolume>().ok();
    let channels = sides
        .as_ref()
        .and_then(|a| {
            let mut v = vec![0.; a.GetChannelCount().ok()? as usize];
            a.GetAllVolumes(&mut v).ok()?;
            Some(v)
        })
        .unwrap_or_default();

    // S_FALSE も成功扱いになるため、システム音は S_OK の場合に限定する。
    let system = ctl.IsSystemSoundsSession().0 == 0;
    let path = if system || pid == 0 {
        None
    } else {
        process(pid)
    };
    let name = if system {
        tr!("システム音", "System sounds").into()
    } else {
        path.as_ref()
            .map(|p| p.rsplit('\\').next().unwrap().to_owned())
            .or_else(|| {
                s.GetDisplayName()
                    .and_then(|p| take(p))
                    .ok()
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or(tr!("アプリ", "App").into())
    };
    Ok(Some(Row {
        meter: s.cast().ok(),
        peak: 0.,
        key: (id.into(), take(ctl.GetSessionInstanceIdentifier()?)?),
        output: output.into(),
        path: path.map(|p| p.to_lowercase()),
        name,
        pid,
        system,
        active: state == AudioSessionStateActive,
        volume: simple.GetMasterVolume()?,
        muted: simple.GetMute()?.as_bool(),
        channels,
        simple,
        sides,
    }))
}

// --------------------
// 一つの出力のセッションを集め、個々の取得失敗は件数に残して列挙を続ける。
unsafe fn device(
    d: IMMDevice,
    rows: &mut Vec<Row>,
    errors: &mut usize,
    index: u32,
) -> Result<String> {
    let id = take(d.GetId()?)?;
    let label = d
        .OpenPropertyStore(STGM_READ)
        .and_then(|p| p.GetValue(&PKEY_Device_FriendlyName))
        .and_then(|v| StructuredStorage::PropVariantToStringAlloc(&v))
        .and_then(|p| take(p))
        .unwrap_or_else(|_| id.clone());
    let output = format!("#{}  {}", index + 1, label);

    // 表示用の番号とは別にデバイス ID を各セッションへ渡す。
    let mgr: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
    let list = mgr.GetSessionEnumerator()?;
    for i in 0..list.GetCount()? {
        match list.GetSession(i).and_then(|s| row(s, &id, &output)) {
            Ok(Some(r)) => rows.push(r),
            Ok(None) => (),
            Err(_) => *errors += 1,
        }
    }
    Ok(id)
}

// --------------------
// 利用中の再生デバイスを列挙し、自動適用の判定に使う取得済みの出力 ID も返す。
pub unsafe fn scan() -> Result<(Vec<Row>, usize, Vec<String>)> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let ds = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let count = ds.GetCount()?;
    let mut rows = vec![];
    let mut errors = 0;
    let mut ids = vec![];
    for i in 0..count {
        match ds
            .Item(i)
            .and_then(|d| device(d, &mut rows, &mut errors, i))
        {
            Ok(id) => ids.push(id),
            Err(_) => errors += 1,
        }
    }
    rows.sort_by(|a, b| (&a.name, &a.key).cmp(&(&b.name, &b.key)));
    Ok((rows, errors, ids))
}

// --------------------
// 音量を書き換えずに、実機でセッションとピーク値を読み取れることを確認する。
#[test]
fn read_only() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        {
            let (rows, errors, ids) = scan().unwrap();
            let count = ids.len();
            println!(
                "outputs={count} rows={} errors={errors} stereo={} system={}",
                rows.len(),
                rows.iter().filter(|r| r.channels.len() >= 2).count(),
                rows.iter().filter(|r| r.system).count()
            );
            assert!(count > 0 && !rows.is_empty());

            // 瞬間的な無音とメーター取得失敗を区別するため、時間を空けて複数回読む。
            let meters = rows.iter().filter(|r| r.sample().is_some()).count();
            let mut values = std::collections::HashSet::new();
            for _ in 0..25 {
                for r in &rows {
                    if let Some(v) = r.sample().filter(|v| *v > 0.) {
                        values.insert(v.to_bits());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            println!("meters={meters} distinct_nonzero_peaks={}", values.len());
            assert!(meters > 0);
        }
        CoUninitialize();
    }
}

// --------------------
// 不正な操作の拒否と、左右以外のチャンネルを保持することを検証する。
#[test]
fn safety() {
    use Change::*;
    assert_eq!(command(Both, false, 2), None);
    assert_eq!(command(Both, true, 1), None);
    assert_eq!(command(Both, true, 8), Some(Both));
    assert_eq!(command(Side(2, 0.5), false, 8), None);
    assert_eq!(command(Volume(1.1), false, 2), None);
    let mut data = [0.1259, 0.1259, 0.43];
    assert!(restore(&mut data));
    assert_eq!(data, [1., 1., 0.43]);
}

// --------------------
// テスト専用の非永続セッションのみを変更し、再生は開始しない。
#[test]
#[ignore = "Windows の音声出力を使う結合テスト"]
fn isolated_session() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let guid = CoCreateGuid()?;
            let fmt = client.GetMixFormat()?;
            let init = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_NOPERSIST,
                1000000,
                0,
                fmt,
                Some(&guid),
            );
            CoTaskMemFree(Some(fmt.cast()));
            init?;
            let ctl: IAudioSessionControl = client.GetService()?;

            // 他のアプリや同一プロセスの別セッションを触らないよう、作成したインスタンスを特定する。
            let id = take(
                ctl.cast::<IAudioSessionControl2>()?
                    .GetSessionInstanceIdentifier()?,
            )?;

            // 別ウィンドウの一覧更新を確認する場合だけ、再生せずに待機する。
            if std::env::var_os("MIXDESK_TEST_HOLD").is_some() {
                std::thread::sleep(std::time::Duration::from_secs(6));
            }
            let (mut rows, _, _) = scan()?;
            let a = rows
                .iter_mut()
                .find(|r| r.pid == std::process::id() && r.key.1 == id)
                .unwrap();
            let sides = a.sides.clone().unwrap();
            use Change::*;
            a.apply(Volume(0.63), false)?;
            a.apply(Mute(true), false)?;
            a.apply(Side(0, 0.1259), false)?;
            a.apply(Side(1, 0.21), false)?;

            // 初期音量はミュートや左右を触らず、手動値は再読込時にも保護する。
            a.initial(0.5)?;
            assert!((a.simple.GetMasterVolume()? - 0.63).abs() < 0.0001);
            a.apply(Volume(1.), false)?;
            a.initial(0.7)?;
            assert!((a.simple.GetMasterVolume()? - 0.7).abs() < 0.0001);
            assert!(a.simple.GetMute()?.as_bool());
            a.apply(Volume(0.63), false)?;
            a.apply(Both, false)?;
            assert!((sides.GetChannelVolume(0)? - 0.1259).abs() < 0.0001);
            assert!((sides.GetChannelVolume(1)? - 0.21).abs() < 0.0001);
            a.apply(Both, true)?;
            assert_eq!(sides.GetChannelVolume(0)?, 1.);
            assert_eq!(sides.GetChannelVolume(1)?, 1.);
            assert!((a.simple.GetMasterVolume()? - 0.63).abs() < 0.0001);
            assert!(a.simple.GetMute()?.as_bool());
            a.apply(Volume(1.), false)?;
            a.initial(0.5)?;
            assert_eq!(a.simple.GetMasterVolume()?, 0.5);
            assert_eq!(sides.GetChannelVolume(0)?, 1.);
            assert_eq!(sides.GetChannelVolume(1)?, 1.);
            a.apply(Mute(false), false)?;
            assert!(!a.simple.GetMute()?.as_bool());

            // 画面操作後にも Core Audio 側の実値を確認できるよう、参照を保持する。
            let simple = a.simple.clone();
            let test_row = rows
                .into_iter()
                .find(|r| r.key.1 == id && r.pid == std::process::id())
                .unwrap();
            crate::exercise_window(test_row);
            assert!((simple.GetMasterVolume()? - 0.7).abs() < 0.0001);
            assert!(simple.GetMute()?.as_bool());
            assert_eq!(sides.GetChannelVolume(0)?, 1.);
            assert_eq!(sides.GetChannelVolume(1)?, 1.);
        }
        CoUninitialize();
        Ok(())
    }
}
