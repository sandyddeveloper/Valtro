//! Decodes custom user audio files (`.wav`, `.mp3`, `.m4a`, `.aac`, `.flac`, `.wma`, `.ogg`, `.opus`) to PCM.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaBuffer, IMFSample, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    MF_VERSION, MFAudioFormat_PCM, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Audio,
    MFSTARTUP_NOSOCKET, MFStartup,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, Result};

use super::tones::PcmClip;

const MAX_SECONDS: usize = 45;
pub const AUDIO_EXTENSIONS: &str = "*.wav;*.mp3;*.m4a;*.aac;*.flac;*.wma;*.ogg;*.opus";

/// Loads a custom sound file into normalized 16-bit PCM (`None` on missing/unreadable/invalid media).
pub fn load_file(path: &Path) -> Option<PcmClip> {
    if !path.is_file() {
        return None;
    }
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        && let Some(clip) = parse_pcm_wav(&std::fs::read(path).ok()?)
    {
        return Some(clip);
    }
    decode_media_foundation(path).ok()
}

/// Parses standard uncompressed 16-bit PCM RIFF/WAVE bytes into `PcmClip`.
pub fn parse_pcm_wav(bytes: &[u8]) -> Option<PcmClip> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let (mut channels, mut sample_rate, mut bits) = (0u16, 0u32, 0u16);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && data_end - data_start >= 16 {
            let fmt = u16::from_le_bytes(bytes[data_start..data_start + 2].try_into().ok()?);
            if fmt != 1 {
                return None;
            }
            channels = u16::from_le_bytes(bytes[data_start + 2..data_start + 4].try_into().ok()?);
            sample_rate = u32::from_le_bytes(bytes[data_start + 4..data_start + 8].try_into().ok()?);
            bits = u16::from_le_bytes(bytes[data_start + 14..data_start + 16].try_into().ok()?);
        } else if id == b"data" && channels > 0 && sample_rate > 0 && bits == 16 {
            let max_bytes = sample_rate as usize * usize::from(channels) * 2 * MAX_SECONDS;
            let take = (data_end - data_start).min(max_bytes) & !1;
            let samples = bytes[data_start..data_start + take]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>();
            return (!samples.is_empty()).then_some(PcmClip { sample_rate, channels, samples });
        }
        pos = data_start + size + (size & 1);
    }
    None
}

fn decode_media_foundation(path: &Path) -> Result<PcmClip> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
        let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)?;
        let target = MFCreateMediaType()?;
        target.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        target.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        target.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, None, &target)?;
        let out_type = reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32)?;
        let sample_rate = out_type.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?.max(8_000);
        let channels = (out_type.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as u16).clamp(1, 2);
        let max_samples = sample_rate as usize * usize::from(channels) * MAX_SECONDS;
        let mut samples = Vec::new();
        while samples.len() < max_samples {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(s) = sample
                && let Ok(buf) = s.ConvertToContiguousBuffer()
            {
                read_buffer(&buf, max_samples, &mut samples)?;
            }
            if flags != 0 {
                break;
            }
        }
        Ok(PcmClip { sample_rate, channels, samples })
    }
}

unsafe fn read_buffer(buf: &IMFMediaBuffer, max_samples: usize, out: &mut Vec<i16>) -> Result<()> {
    let mut ptr = std::ptr::null_mut();
    let mut len = 0u32;
    unsafe { buf.Lock(&mut ptr, None, Some(&mut len))? };
    let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    let need = max_samples.saturating_sub(out.len());
    out.extend(slice.chunks_exact(2).take(need).map(|c| i16::from_le_bytes([c[0], c[1]])));
    unsafe { buf.Unlock() }
}

/// Opens Windows' native file dialog to pick a custom alert audio file.
pub fn pick_audio_file(owner: HWND, title: &str, filter_label: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST).ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        let name = HSTRING::from(filter_label);
        let spec = HSTRING::from(AUDIO_EXTENSIONS);
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(name.as_ptr()), pszSpec: windows::core::PCWSTR(spec.as_ptr()) }]).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = raw.to_string().ok()?;
        CoTaskMemFree(Some(raw.0 as *const _));
        Some(s)
    }
}
