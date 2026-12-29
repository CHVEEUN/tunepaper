//! Reads and sets the volume: of Spotify in the Windows volume mixer, or of the PC's default speaker.
use super::{note, post, Event};
use crate::volume::{Do, Target};
use std::sync::mpsc::{channel, Sender};
use windows::{core::{Interface, Result}, Win32::{Media::Audio::{Endpoints::IAudioEndpointVolume, *}, System::Com::*}};

/// Runs on its own thread, because sound drivers can be slow to answer.
pub fn start() -> Sender<Do> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // Kept from the read, so a change of speakers while dragging does not carry the volume over.
        let mut ports = Vec::new();
        for d in rx {
            match d {
                Do::Read(t, turn) => {
                    ports = find(t).unwrap_or_else(|e| { note(&format!("volume: {e}")); vec![] });
                    let v = ports.iter().filter_map(|p| p.get().ok()).max();
                    post(Event::VolumeRead(turn, v));
                }
                Do::Write(_, v) => {
                    ports.iter().for_each(|p| { p.set(v).ok(); });
                    post(Event::VolumeSet);
                }
            }
        }
    });
    tx
}
enum Port {
    App(ISimpleAudioVolume),
    Speaker(IAudioEndpointVolume),
}
impl Port {
    unsafe fn get(&self) -> Result<i32> {
        let (v, muted) = match self {
            Port::App(p) => (p.GetMasterVolume()?, p.GetMute()?),
            Port::Speaker(p) => (p.GetMasterVolumeLevelScalar()?, p.GetMute()?),
        };
        Ok(if muted.as_bool() { 0 } else { (v * 100.).round() as i32 })
    }
    unsafe fn set(&self, v: i32) -> Result<()> {
        let (level, none) = (v as f32 / 100., std::ptr::null());
        match self {
            Port::App(p) => {
                p.SetMasterVolume(level, none)?;
                if v > 0 { p.SetMute(false, none)? }
            }
            Port::Speaker(p) => {
                p.SetMasterVolumeLevelScalar(level, none)?;
                if v > 0 { p.SetMute(false, none)? }
            }
        }
        Ok(())
    }
}
unsafe fn find(t: Target) -> Result<Vec<Port>> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    if t == Target::Pc {
        return Ok(vec![Port::Speaker(all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?)]);
    }
    // Windows can send one app to another speaker, so look at all of them.
    let (mut found, speakers) = (vec![], all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?);
    for i in 0..speakers.GetCount()? {
        let Ok(m) = speakers.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
        let apps = m.GetSessionEnumerator()?;
        for j in 0..apps.GetCount()? {
            let app: IAudioSessionControl2 = apps.GetSession(j)?.cast()?;
            // The identifier holds the path of the program.
            let Ok(name) = app.GetSessionIdentifier() else { continue };
            let spotify = name.to_string().unwrap_or_default().to_ascii_lowercase().contains("\\spotify.exe");
            CoTaskMemFree(Some(name.0 as _));
            if spotify { found.push(Port::App(app.cast()?)) }
        }
    }
    Ok(found)
}
