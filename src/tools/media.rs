//! Sound and video into other formats, with Windows' own transcoder.

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::core::{HSTRING, Result};

use super::convert::To;
use crate::i18n::tr;
use crate::log;

const LOOK: Duration = Duration::from_millis(100);
const SMALL_SIDE: f64 = 720.0;

fn profile(to: To) -> Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        To::Mp4Small => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p),
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}

pub(super) fn small_size(w: u32, h: u32) -> (u32, u32) {
    let k = (SMALL_SIDE / f64::from(w.min(h).max(1))).min(1.0);
    let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

pub(super) fn small_rate(rate: u32, own: (u32, u32), new: (u32, u32)) -> u32 {
    let points = |s: (u32, u32)| f64::from(s.0.max(1)) * f64::from(s.1.max(1));
    (f64::from(rate) * (points(new) / points(own)).min(1.0)) as u32
}

fn fit_small(profile: &MediaEncodingProfile, source: &StorageFile) -> Result<()> {
    let own = MediaEncodingProfile::CreateFromFileAsync(source)?.join()?.Video()?;
    let made = profile.Video()?;
    let (w, h) = (own.Width()?, own.Height()?);
    if w == 0 || h == 0 {
        return Ok(());
    }
    let new = small_size(w, h);
    made.SetWidth(new.0)?;
    made.SetHeight(new.1)?;
    let rate = small_rate(own.Bitrate()?, (w, h), new);
    if rate > 0 {
        made.SetBitrate(rate.min(made.Bitrate()?))?;
    }
    Ok(())
}

fn why(reason: TranscodeFailureReason) -> &'static str {
    match reason {
        TranscodeFailureReason::CodecNotFound => tr("Windows has no support for this file's format"),
        TranscodeFailureReason::InvalidProfile => tr("This file can't be made into that format"),
        _ => tr("This file couldn't be converted"),
    }
}

pub fn convert(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> std::result::Result<(), String> {
    let done = run(from, to_file, to, stop, progress);
    done.unwrap_or_else(|e| {
        log::debug(&format!("convert: {e}"));
        Err(tr("This file couldn't be converted").into())
    })
}

type Outcome = std::result::Result<(), String>;

fn run(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
    let profile = profile(to)?;
    if to == To::Mp4Small {
        fit_small(&profile, &source)?;
    }
    let coder = MediaTranscoder::new()?;
    let ready = coder.PrepareFileTranscodeAsync(&source, &made, &profile)?.join()?;
    if !ready.CanTranscode()? {
        return Ok(Err(why(ready.FailureReason()?).into()));
    }
    let job = ready.TranscodeAsync()?;
    enum Word {
        Part(f64),
        Over(AsyncStatus),
    }
    let (say, hear) = channel();
    let over = say.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
        let _ = say.send(Word::Part(p));
        Ok(())
    }))?;
    job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
        let _ = over.send(Word::Over(s));
        Ok(())
    }))?;
    let mut stopping = false;
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(Word::Part(p)) => progress((p / 100.0).clamp(0.0, 1.0) as f32),
            Ok(Word::Over(AsyncStatus::Completed)) => return Ok(Ok(())),
            Ok(Word::Over(_)) if stopping => return Ok(Err(String::new())),
            Ok(Word::Over(_)) | Err(RecvTimeoutError::Disconnected) => {
                job.GetResults()?;
                return Ok(Err(tr("This file couldn't be converted").into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}
