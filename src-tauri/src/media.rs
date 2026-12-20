//! What is playing on the PC, the sound volume and how busy the machine is, for the in-game overlay.
//! The music controls are the system's own: they work with Spotify, YouTube Music and any other player.

use serde::Serialize;
use std::sync::Mutex;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

/// Larger covers than this are not worth reading.
const ART_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Serialize)]
pub struct Playing {
    title: String,
    artist: String,
    /// The player, as the system knows it.
    app: String,
    playing: bool,
    previous: bool,
    next: bool,
    /// Where the song is and how long it is, in seconds. Zero when the player does not tell.
    position: i64,
    length: i64,
    /// The player accepts going to another point of the song.
    seek: bool,
}

/// Units in which Windows measures time, per second.
const TICKS: i64 = 10_000_000;
/// From 1601, where Windows starts counting, to 1970.
const EPOCH: i64 = 11_644_473_600;

/// The player only tells where it is now and then: the rest is counted from there.
fn timeline(session: &Session, playing: bool) -> Option<(i64, i64)> {
    let line = session.GetTimelineProperties().ok()?;
    let length = line.EndTime().ok()?.Duration / TICKS;
    let mut position = line.Position().ok()?.Duration / TICKS;
    if playing {
        let told = line.LastUpdatedTime().ok()?.UniversalTime / TICKS - EPOCH;
        position += (crate::play::now() - told).clamp(0, length);
    }
    (length > 0).then(|| (position.clamp(0, length), length))
}

fn text(e: windows::core::Error) -> String {
    format!("Windows could not control the music: {}", e.message())
}

fn sessions() -> windows::core::Result<(Vec<Session>, Option<Session>)> {
    let manager = Manager::RequestAsync()?.join()?;
    Ok((manager.GetSessions()?.into_iter().collect(), manager.GetCurrentSession().ok()))
}

fn is_playing(session: &Session) -> bool {
    session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
}

/// The player to control: the one making sound or, with none, the last one used.
fn session() -> windows::core::Result<Option<Session>> {
    let (all, current) = sessions()?;
    if let Some(current) = current.clone().filter(is_playing) {
        return Ok(Some(current));
    }
    Ok(all.into_iter().find(is_playing).or(current))
}

pub fn playing() -> Option<Playing> {
    let session = session().ok()??;
    let about = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let can = session.GetPlaybackInfo().and_then(|i| i.Controls()).ok();
    let playing = is_playing(&session);
    let (position, length) = timeline(&session, playing).unwrap_or_default();
    Some(Playing {
        title: about.Title().unwrap_or_default().to_string(),
        artist: about.Artist().unwrap_or_default().to_string(),
        app: session.SourceAppUserModelId().unwrap_or_default().to_string(),
        playing,
        position,
        length,
        seek: length > 0 && can.as_ref().is_some_and(|c| c.IsPlaybackPositionEnabled().unwrap_or(false)),
        previous: can.as_ref().is_some_and(|c| c.IsPreviousEnabled().unwrap_or(false)),
        next: can.as_ref().is_some_and(|c| c.IsNextEnabled().unwrap_or(false)),
    })
}

/// Cover of what is playing. Empty if the player does not give one.
#[tauri::command(async)]
pub fn media_art() -> tauri::ipc::Response {
    let read = || -> windows::core::Result<Vec<u8>> {
        let Some(session) = session()? else { return Ok(Vec::new()) };
        let stream = session.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size > ART_LIMIT {
            return Ok(Vec::new());
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let mut bytes = vec![0; reader.LoadAsync(size as u32)?.join()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    tauri::ipc::Response::new(read().unwrap_or_default())
}

#[tauri::command(async)]
pub fn media_action(action: String) -> Result<(), String> {
    let Some(session) = session().map_err(text)? else { return Err("Nothing is playing".into()) };
    let asked = match action.as_str() {
        "toggle" => session.TryTogglePlayPauseAsync(),
        "next" => session.TrySkipNextAsync(),
        "previous" => session.TrySkipPreviousAsync(),
        _ => return Err("Unknown action".into()),
    };
    asked.and_then(|a| a.join()).map(|_| ()).map_err(text)
}

/// Goes to a point of the song, in seconds.
#[tauri::command(async)]
pub fn media_seek(position: i64) -> Result<(), String> {
    let Some(session) = session().map_err(text)? else { return Err("Nothing is playing".into()) };
    let position = position.clamp(0, i64::MAX / TICKS) * TICKS;
    match session.TryChangePlaybackPositionAsync(position).and_then(|a| a.join()).map_err(text)? {
        true => Ok(()),
        false => Err("The player did not accept the new position".into()),
    }
}

/// Pauses every player, before another starts.
pub fn pause_all() {
    for session in sessions().map(|(all, _)| all).unwrap_or_default().iter().filter(|s| is_playing(s)) {
        session.TryPauseAsync().and_then(|a| a.join()).ok();
    }
}

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: COM stays on in this thread, which belongs to the app; asking again does nothing.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

/// Volume from 0 to 100 and whether it is muted. `None` without a sound device.
pub fn volume() -> Option<(u8, bool)> {
    let endpoint = endpoint().ok()?;
    // SAFETY: the functions only read values.
    unsafe { Some(((endpoint.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8, endpoint.GetMute().ok()?.as_bool())) }
}

#[tauri::command(async)]
pub fn set_volume(level: u8, muted: bool) -> Result<(), String> {
    let set = || -> windows::core::Result<()> {
        let endpoint = endpoint()?;
        // SAFETY: the functions only take values.
        unsafe {
            endpoint.SetMasterVolumeLevelScalar(f32::from(level.min(100)) / 100.0, std::ptr::null())?;
            endpoint.SetMute(muted, std::ptr::null())
        }
    };
    set().map_err(|e| format!("Windows could not change the volume: {}", e.message()))
}

/// Use of the processor, video card and memory, in percentage.
#[derive(Serialize, Default, Clone, Copy)]
pub struct Load {
    cpu: Option<u8>,
    gpu: Option<u8>,
    memory: Option<u8>,
}

struct Meter {
    query: isize,
    gpu: isize,
    times: (u64, u64),
}

// Each reading compares with the previous one.
static METER: Mutex<Option<Meter>> = Mutex::new(None);

fn cpu_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 3];
    let [idle, kernel, user] = &mut t;
    // SAFETY: the three values live until the end of the call.
    if unsafe { windows_sys::Win32::System::Threading::GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [idle, kernel, user] = t.map(|t| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime));
    // The kernel time already includes the idle time.
    Some((idle, kernel + user))
}

fn memory() -> Option<u8> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: the structure declares its own size.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.dwMemoryLoad as u8)
    }
}

/// Adds up what every program uses of the 3D engine, as Task Manager does.
fn gpu(counter: isize) -> Option<u8> {
    use windows_sys::Win32::System::Performance::{PdhGetFormattedCounterArrayW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE};
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY: the first call only tells the size; the buffer has it, with the structure's alignment.
    unsafe {
        PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if size == 0 || PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
            return None;
        }
        // 0 and 1 are the two kinds of valid reading.
        let valid = std::slice::from_raw_parts(items, count as usize).iter().filter(|i| i.FmtValue.CStatus <= 1);
        let total: f64 = valid.map(|i| i.FmtValue.Anonymous.doubleValue).sum();
        Some(total.round().clamp(0.0, 100.0) as u8)
    }
}

pub fn load() -> Load {
    use windows_sys::Win32::System::Performance::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhOpenQueryW};
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(times) = cpu_times() else { return Load::default() };
    let Some(m) = meter.as_mut() else {
        let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage\0".encode_utf16().collect();
        let (mut query, mut gpu) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: the path ends in zero. The query stays open while the app runs.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) == 0 {
                PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut gpu);
                PdhCollectQueryData(query);
            }
        }
        *meter = Some(Meter { query: query as isize, gpu: gpu as isize, times });
        return Load { memory: memory(), ..Load::default() };
    };
    let (idle, total) = (times.0.saturating_sub(m.times.0), times.1.saturating_sub(m.times.1));
    m.times = times;
    let cpu = (total > 0).then(|| (100 - (idle * 100 / total).min(100)) as u8);
    // SAFETY: the query was opened above and is only used under the lock.
    let gpu = if m.gpu != 0 && unsafe { PdhCollectQueryData(m.query as _) } == 0 { gpu(m.gpu) } else { None };
    Load { cpu, gpu, memory: memory() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn measures_the_machine() {
        super::load();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let load = super::load();
        assert!(load.cpu.is_some_and(|v| v <= 100));
        assert!(load.memory.is_some_and(|v| v > 0 && v <= 100));
    }
}
