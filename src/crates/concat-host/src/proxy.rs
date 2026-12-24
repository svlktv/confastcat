// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors

//! Proxies: a smaller copy of every video, written once into the project's
//! cache, with every frame a keyframe, that scrubbing, playback and the
//! filmstrips read instead of the original.
//!
//! Two costs, one copy. A 4K file decodes at a few frames a second on a
//! laptop without hardware decode; its quarter-size copy at dozens. And a
//! camera's or a phone's file has a keyframe every second or two, so the
//! frame under a scrub is decoded from the keyframe before it through
//! every frame between: on a 1080x1920 phone clip, 440 ms a jump on an
//! i5-6400, which is a scrub that lags the hand. The copy has every frame
//! a keyframe (see `VideoCodec::Mpeg4`), so any frame is one decode - 1.6
//! ms at 540x960 - and every video gets one, whatever its size: the seek
//! is as slow on an HD file as on a 4K one.
//!
//! Written on the scheduler's proxy lane - one at a time, on two threads,
//! so the machine stays usable meanwhile - and adopted into the reader
//! pool as the file's stand-in. A request that asks for the proxy reads
//! it; the resting monitor and the export never do, and see the original.
//! The copy is named after the file's path, size and modification time, so
//! a file replaced on disk gets a fresh one and the old copy is swept with
//! the rest of the cache.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use concat_core::frame::Signal;
use concat_core::time::{FrameRate, Rational};
use concat_media::decode::{DecodeOptions, Decoder, FrameSource};
use concat_media::{ColorRange, EncodeOptions, Encoder, FrameSink, Priority, RateMode, VideoCodec};

/// The proxy's long side is the original's divided by this, and never
/// shorter than [`SHORTEST_LONG_SIDE`].
const DIVISOR: u32 = 4;
const SHORTEST_LONG_SIDE: u32 = 960;

/// What a proxy is written as, in its name: a copy written to another
/// recipe is another copy. Bumped when the recipe changes, so the copies
/// an earlier build wrote by frame count rather than presentation time
/// are written again and the old ones swept.
const RECIPE: &str = "intra-2-pts";

/// Whether a `width` by `height` file is worth a proxy: every video with
/// a picture. The seek a proxy saves costs as much on an HD file as on a
/// 4K one; only the decode it saves grows with the size.
pub fn wanted(width: u32, height: u32) -> bool {
    width > 0 && height > 0
}

/// The proxy's size for a `width` by `height` original: the long side a
/// quarter of the original's, not under [`SHORTEST_LONG_SIDE`] and never
/// over the original, the aspect kept, both sides even.
pub fn size_for(width: u32, height: u32) -> (u32, u32) {
    let (width, height) = (width.max(2), height.max(2));
    let long = width.max(height);
    let target = (long / DIVISOR).max(SHORTEST_LONG_SIDE).min(long);
    let scale = f64::from(target) / f64::from(long);
    let side = |px: u32| (((f64::from(px) * scale).round() as u32) & !1).max(2);
    (side(width), side(height))
}

/// Where the proxy of `media` lives under `project`: named by the file's
/// path, size and modification time, and by the range it is read as,
/// since the copy is written from the corrected picture and a correction
/// changed is a different copy - and by whether the file is HDR, whose
/// proxy keeps its signal, so the tone-mapped copies earlier builds wrote
/// of one are written again. None for a file that cannot be stat'ed,
/// which cannot be read either.
pub fn path_for(
    project: &Path,
    media: &str,
    range: Option<ColorRange>,
    hdr: bool,
) -> Option<PathBuf> {
    let meta = std::fs::metadata(media).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    RECIPE.hash(&mut hasher);
    media.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    if let Some(range) = range {
        range.name().hash(&mut hasher);
    }
    if hdr {
        "hdr".hash(&mut hasher);
    }
    if let Ok(modified) = meta.modified()
        && let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH)
    {
        since.as_secs().hash(&mut hasher);
    }
    Some(
        project
            .join("cache")
            .join("proxy")
            .join(format!("{:016x}.mp4", hasher.finish())),
    )
}

/// The proxy of `media` under `project`, read as `range`, when it has
/// been written - an HDR one or an SDR one, whichever there is: a
/// filmstrip reads either.
pub fn existing(project: &Path, media: &str, range: Option<ColorRange>) -> Option<PathBuf> {
    [true, false]
        .into_iter()
        .filter_map(|hdr| path_for(project, media, range, hdr))
        .find(|path| path.is_file())
}

/// Sees to it that `media` - `width` by `height`, read as `range` - has
/// a proxy when it is worth one: an existing copy is adopted into the
/// reader pool at once; otherwise one is queued to be written on the
/// proxy lane and adopted when done. Asking again while it is being
/// written is free. Returns whether the file has, or will have, a proxy.
pub fn ensure(
    project: &Path,
    media: &str,
    width: u32,
    height: u32,
    range: Option<ColorRange>,
    hdr: bool,
) -> bool {
    if !wanted(width, height) {
        return false;
    }
    let Some(target) = path_for(project, media, range, hdr) else {
        return false;
    };
    let pool = crate::scheduler().pool();
    if target.is_file() {
        if pool.proxy_of(Path::new(media)).as_deref() != Some(target.as_path()) {
            pool.adopt_proxy(Path::new(media), target);
        }
        return true;
    }
    let writing = writing();
    {
        let mut writing = writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !writing.insert(target.clone()) {
            return true;
        }
    }
    let source = media.to_owned();
    let size = size_for(width, height);
    set_progress(&source, Some(0.0));
    crate::scheduler().submit(Priority::Proxy, move || {
        let written = write(&source, &target, size, range);
        set_progress(&source, None);
        match written {
            Ok(()) => {
                crate::scheduler()
                    .pool()
                    .adopt_proxy(Path::new(&source), target.clone());
                log::info!("{source}: proxy written to {}", target.display());
            }
            Err(error) => log::warn!("{source}: no proxy: {error}"),
        }
        writing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&target);
    });
    true
}

/// The proxies being written now, by target, so one is never queued
/// twice and a sweep leaves it for its writer to finish.
fn writing() -> &'static Mutex<HashSet<PathBuf>> {
    static WRITING: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    WRITING.get_or_init(|| Mutex::new(HashSet::new()))
}

/// How far each file's proxy is, 0 to 1, by the file's path: queued at 0,
/// moved on as its frames are written, gone once it is there or has
/// failed. What a card says while a scrub over the file still lags.
fn preparing() -> &'static Mutex<std::collections::HashMap<String, f32>> {
    static PREPARING: OnceLock<Mutex<std::collections::HashMap<String, f32>>> = OnceLock::new();
    PREPARING.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// How far the proxy of the file at `media` is, 0 to 1, while it is queued
/// or being written; None once it is there, or for a file that gets none.
pub fn progress(media: &str) -> Option<f32> {
    preparing()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(media)
        .copied()
}

/// Whether any proxy is queued or being written: while one is, a window
/// showing [`progress`] has something to redraw.
pub fn any_preparing() -> bool {
    !preparing()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty()
}

fn set_progress(media: &str, done: Option<f32>) {
    let mut preparing = preparing()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match done {
        Some(fraction) => {
            preparing.insert(media.to_owned(), fraction.clamp(0.0, 1.0));
        }
        None => {
            preparing.remove(media);
        }
    }
}

/// Removes the proxies under `project` that `keep` does not name: the
/// copies of media no longer in the project, or read as a range they no
/// longer are. Nothing else sweeps this folder, and there is a proxy of
/// every video the project ever held (audit 2026-09-23, #15). One being written is left for its writer.
/// Returns how many files went.
pub fn sweep(project: &Path, keep: &HashSet<PathBuf>) -> usize {
    let dir = project.join("cache").join("proxy");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let writing = writing()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // The writer registers its final path but works beside it until rename.
    // Keep active partials only; leftovers from a crash remain removable.
    let partials: HashSet<_> = writing
        .iter()
        .map(|target| target.with_extension("part.mp4"))
        .collect();
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "mp4")
            && !keep.contains(&path)
            && !writing.contains(&path)
            && !partials.contains(&path)
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

/// The reader indexes pictures on the capture grid, not at the average
/// number of pictures per second. Take the nearest tick on that grid,
/// allowing for containers with millisecond timestamps. A clock more
/// irregular than that is safer read directly than flattened into a
/// wrong proxy. Compute from each PTS independently, without float drift
/// or overflowing a Rational on an outlying timestamp.
fn proxy_tick(at: Option<Rational>, cadence: FrameRate) -> Option<i64> {
    let at = at?;
    if at.is_negative() {
        return None;
    }
    let fps = cadence.fps();
    let units = i128::from(at.numerator()) * i128::from(fps.numerator());
    let step = i128::from(at.denominator()) * i128::from(fps.denominator());
    let tick = (units + step / 2) / step;
    let error = (tick * step - units).abs();
    if error * 1_000 > i128::from(at.denominator()) * i128::from(fps.numerator())
        || error * 4 > step
    {
        return None;
    }
    i64::try_from(tick).ok()
}

/// Writes the proxy of `source`, read as `range`, at `size` to `target`:
/// the working codec (see [`VideoCodec::WORKING`]), two threads, in
/// software, into a temporary name
/// that is moved into place only when whole, so a copy that is there is a
/// copy that is complete. The copy is tagged video range and converted to
/// match, so it is read as it is and needs no correction of its own. An
/// HDR source's copy keeps its signal - HEVC in ten bits, HLG or PQ as the
/// source is, on the hardware encoder where there is one - so an HDR
/// timeline plays it as the original draws when paused.
pub fn write(
    source: &str,
    target: &Path,
    (width, height): (u32, u32),
    range: Option<ColorRange>,
) -> Result<(), String> {
    let info = concat_media::probe(source).map_err(|error| error.to_string())?;
    let (rate, average, signal) = info
        .video
        .as_ref()
        .map(|video| (video.cadence, video.frame_rate, video.signal))
        .ok_or_else(|| "no video stream".to_owned())?;
    // A proxy has no alpha channel, so a see-through file's copy would
    // play with its clear parts black, over everything below it. Such a
    // file plays from itself.
    if info.video.as_ref().is_some_and(|video| video.alpha) {
        return Err("its picture has an alpha channel, which a proxy would lose".to_owned());
    }
    let hdr = matches!(signal, Signal::Hlg | Signal::Pq);
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    // Written beside the target under a name the muxer still knows the
    // format of, and moved into place only when whole.
    let partial = target.with_extension("part.mp4");
    let options = DecodeOptions::default()
        .scaled_to(width, height)
        // confastcat, 2026-12-14. Two codec threads also on CPU fallback.
        .threaded(2)
        .in_range(range)
        .deep(hdr);
    let mut decoder = Decoder::open_proxy(source, &options).map_err(|error| error.to_string())?;
    let encoding = EncodeOptions {
        codec: if hdr {
            VideoCodec::Hevc
        } else {
            VideoCodec::WORKING
        },
        preset: "veryfast".to_owned(),
        crf: 23,
        // A proxy is a working copy: the CRF says how good, and no
        // bitrate target ever applies to it.
        rate_mode: RateMode::Vbr,
        bitrate_kbps: 0,
        ten_bit: false,
        color_range: ColorRange::Limited,
        // HEVC in ten bits costs the CPU far more than H.264 does; the
        // media engine does it for nothing where there is one.
        hardware: hdr,
        threads: 2,
        software_only: false,
    };
    let mut encoder = if hdr {
        Encoder::create_hdr(&partial, width, height, rate, &encoding, signal)
    } else {
        Encoder::create(&partial, width, height, rate, &encoding)
    }
    .map_err(|error| error.to_string())?;
    // How many frames to expect, for the card's progress; a file whose
    // length is unknown says nothing until it is done.
    let expected = info
        .duration
        .map(|duration| duration.as_f64() * average.fps().as_f64())
        .filter(|frames| *frames >= 1.0);
    // A dense copy needs no timing table. Only remember a new run
    // when the next picture skips one or more grid ticks.
    let mut gaps = Vec::new();
    let mut next = 0;
    let result = (|| {
        while let Some(frame) = decoder.next_frame().map_err(|error| error.to_string())? {
            let tick = proxy_tick(decoder.position(), rate)
                .ok_or_else(|| "no reliable proxy clock; reading the original".to_owned())?;
            if next == 0 && tick != 0 {
                return Err("non-zero first proxy timestamp; reading the original".to_owned());
            }
            // Only our all-intra encoder has no frame reordering and a
            // complete seek index against which to check a gap. Do not
            // assume a hardware encoder preserves sparse timestamps.
            if tick > next {
                if encoding.codec != VideoCodec::Mpeg4 {
                    return Err("unsupported sparse proxy clock; reading the original".to_owned());
                }
                gaps.push((encoder.written() as usize, tick));
            }
            encoder
                .write_frame_at(&frame, tick)
                .map_err(|error| error.to_string())?;
            next = tick + 1;
            let written = encoder.written();
            // A percent at a time: the lock is shared with the window,
            // which reads it on every publish of the bin.
            if let Some(expected) = expected
                && written.is_multiple_of((expected / 100.0).ceil().max(1.0) as u64)
            {
                set_progress(source, Some((written as f64 / expected) as f32));
            }
        }
        encoder.finish().map_err(|error| error.to_string())
    })();
    // Windows will not rename or delete a file something still holds open,
    // and a finished encoder keeps its output open until it is dropped.
    let pictures = encoder.written() as usize;
    drop(encoder);
    drop(decoder);
    let result = result.and_then(|()| {
        if pictures == 0 {
            return Err("no proxy pictures".to_owned());
        }
        if gaps.is_empty() {
            return Ok(());
        }
        // Sparse copies only: the MP4 muxer may choose another clock.
        // Confirm every seek point and the cadence the reader will use
        // before publishing. No second decode or dense filler frames.
        let copy = concat_media::probe(&partial).map_err(|error| error.to_string())?;
        let video = copy.require_video().map_err(|error| error.to_string())?;
        if video.cadence != rate || video.keyframes.len() != pictures {
            return Err("proxy cadence changed; reading the original".to_owned());
        }
        let mut gaps = gaps.into_iter().peekable();
        let mut expected = 0;
        for (index, &at) in video.keyframes.iter().enumerate() {
            if let Some((_, tick)) = gaps.next_if(|&(start, _)| start == index) {
                expected = tick;
            }
            if proxy_tick(Some(at), rate) != Some(expected) {
                return Err("proxy seek timestamps changed; reading the original".to_owned());
            }
            expected += 1;
        }
        Ok(())
    });
    match result {
        Ok(()) => std::fs::rename(&partial, target)
            .map_err(|error| format!("{}: {error}", target.display())),
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_ticks_are_absolute_and_reject_unreliable_timestamps() {
        let rate = FrameRate::THIRTY;
        assert_eq!(proxy_tick(None, rate), None);
        assert_eq!(proxy_tick(Some(Rational::new(-1, 30)), rate), None);
        assert_eq!(proxy_tick(Some(Rational::new(1, 60)), rate), None);
        assert_eq!(
            proxy_tick(Some(Rational::new(1_467, 1_000)), rate),
            Some(44)
        );
        assert_eq!(proxy_tick(Some(Rational::from_int(i64::MAX)), rate), None);
        let ntsc = FrameRate::NTSC_30;
        let tick = 216_000;
        assert_eq!(proxy_tick(Some(ntsc.time_of_frame(tick)), ntsc), Some(tick));
    }

    #[test]
    fn a_sparse_screen_proxy_keeps_the_pause_in_playback_and_seeks() {
        use concat_media::{FrameRequest, ReaderPool};
        let source = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../concat-media/fixtures/vfr-still-screen.mp4"
        );
        let dir = std::env::temp_dir().join(format!("concat-proxy-vfr-{}", std::process::id()));
        let target = path_for(&dir, source, None, false).expect("fixture");
        let _ = std::fs::remove_file(&target);
        let result = write(source, &target, (32, 32), None);
        if VideoCodec::WORKING != VideoCodec::Mpeg4 {
            assert!(result.is_err());
            assert!(!target.exists() && !target.with_extension("part.mp4").exists());
            return;
        }
        result.expect("writes a sparse proxy");
        let copy = concat_media::probe(&target).expect("probes");
        let video = copy.require_video().expect("video");
        assert_eq!(video.cadence, FrameRate::THIRTY);
        assert_eq!(
            video.keyframes.len(),
            18,
            "no encoded duplicates in the gap"
        );
        assert_eq!(video.keyframes[9], Rational::from_int(2));
        // A cold seek inside the hold, across its end and back, then
        // continuous playback. Compare with the real source, not a mock.
        for indices in [vec![45, 60, 59, 68, 0], (0..69).collect()] {
            let pool = ReaderPool::new(64 << 20, 4);
            pool.adopt_proxy(Path::new(source), target.clone());
            for index in indices {
                let request = FrameRequest::new(source, Rational::new(index, 30), 32, 32);
                let still = pool.frame(&request).expect("source");
                let moving = pool.frame(&request.from_proxy(true)).expect("proxy");
                assert_eq!(still.pixels()[0] > 200, index < 60, "source {index}");
                assert_eq!(moving.pixels()[0] > 200, index < 60, "proxy {index}");
            }
            assert_eq!(pool.proxy_of(Path::new(source)), Some(target.clone()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An HDR file's proxy keeps its signal: HEVC, HLG as the file is,
    /// its grey coming back as the same signal - under a name of its own,
    /// so the tone-mapped copy an earlier build wrote is written again.
    #[test]
    fn an_hdr_file_gets_an_hdr_proxy() {
        use concat_core::frame::{Depth, Frame};
        use concat_core::time::FrameRate;
        if !VideoCodec::Hevc.available() {
            eprintln!("no HEVC encoder in the linked FFmpeg; skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("concat-proxy-hdr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let media = dir.join("iphone.mp4");
        let value = (0.6f64 * 65_535.0).round() as u16;
        {
            let encoder = Encoder::create_hdr(
                &media,
                640,
                360,
                FrameRate::THIRTY,
                &EncodeOptions {
                    codec: VideoCodec::Hevc,
                    preset: "ultrafast".to_owned(),
                    hardware: false,
                    ..EncodeOptions::default()
                },
                Signal::Hlg,
            );
            let mut encoder = match encoder {
                Ok(encoder) => encoder,
                Err(error) if VideoCodec::Hevc.ten_bit_only_on_hardware() => {
                    eprintln!("no ten-bit HEVC encoder opens here ({error}); skipped");
                    return;
                }
                Err(error) => panic!("encodes: {error}"),
            };
            let pixel: Vec<u8> = [value, value, value, u16::MAX]
                .iter()
                .flat_map(|channel| channel.to_le_bytes())
                .collect();
            let frame = Frame::from_rgba64(640, 360, pixel.repeat(640 * 360), Signal::Hlg)
                .expect("a deep frame");
            for _ in 0..6 {
                encoder.write_frame(&frame).expect("writes");
            }
            encoder.finish().expect("finishes");
        }
        let source = media.to_string_lossy().into_owned();
        let project = dir.join("project");
        let target = path_for(&project, &source, None, true).expect("a path");
        assert_ne!(
            Some(&target),
            path_for(&project, &source, None, false).as_ref()
        );
        write(&source, &target, (320, 180), None).expect("writes the proxy");
        let info = concat_media::probe(&target).expect("probes");
        let video = info.video.expect("has pictures");
        assert_eq!((video.codec.as_str(), video.signal), ("hevc", Signal::Hlg));
        let mut decoder =
            Decoder::open(&target, &DecodeOptions::default().deep(true)).expect("opens");
        let frame = decoder.next_frame().expect("decodes").expect("a frame");
        assert_eq!(frame.depth(), Depth::Sixteen);
        let at = ((90 * 320 + 160) * 8) as usize;
        let got = u16::from_le_bytes([frame.pixels()[at], frame.pixels()[at + 1]]);
        assert!(
            got.abs_diff(value) < 1_000,
            "the HLG grey {value} came back {got}"
        );
        assert_eq!(existing(&project, &source, None), Some(target));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_video_with_a_picture_gets_a_proxy() {
        assert!(wanted(1920, 1080));
        assert!(wanted(1080, 1920));
        assert!(wanted(1280, 720));
        assert!(wanted(3840, 2160));
        assert!(!wanted(0, 0));
    }

    /// A file with an alpha channel gets no proxy: the copy would be
    /// opaque, and play black where the file is clear.
    #[test]
    fn a_file_with_alpha_gets_no_proxy() {
        let source = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../concat-media/fixtures/alpha-vp9.webm"
        );
        let dir = std::env::temp_dir().join(format!("concat-proxy-alpha-{}", std::process::id()));
        let target = dir.join("proxy.mp4");
        assert!(write(source, &target, (64, 64), None).is_err());
        assert!(!target.exists(), "nothing written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A proxy's every frame is a keyframe, so a scrub anywhere in it is
    /// one decode, never a walk from a keyframe seconds back.
    #[test]
    fn a_proxy_has_every_frame_a_keyframe() {
        use concat_core::frame::Frame;
        use concat_core::time::FrameRate;
        let dir = std::env::temp_dir().join(format!("concat-proxy-intra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let media = dir.join("phone.mp4");
        {
            let mut encoder = Encoder::create(
                &media,
                320,
                576,
                FrameRate::THIRTY,
                &EncodeOptions {
                    codec: VideoCodec::Mpeg4,
                    preset: "ultrafast".to_owned(),
                    hardware: false,
                    ..EncodeOptions::default()
                },
            )
            .expect("encodes");
            for index in 0..90u8 {
                let mut frame = Frame::black(320, 576);
                frame.fill([index.wrapping_mul(3), 40, 160, 255]);
                encoder.write_frame(&frame).expect("writes");
            }
            encoder.finish().expect("finishes");
        }
        let source = media.to_string_lossy().into_owned();
        let target = dir.join("proxy.mp4");
        write(&source, &target, size_for(320, 576), None).expect("writes the proxy");
        let info = concat_media::probe(&target).expect("probes");
        let video = info.video.expect("has pictures");
        assert_eq!(
            video.keyframes.len(),
            90,
            "every one of the 90 frames is a keyframe"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_proxy_is_a_quarter_of_the_long_side_but_never_tiny_or_larger() {
        assert_eq!(size_for(3840, 2160), (960, 540));
        assert_eq!(size_for(7680, 4320), (1920, 1080));
        // A tall file keeps its way up.
        assert_eq!(size_for(2160, 3840), (540, 960));
        // A file too small for a quarter gets the floor, never upscaled.
        assert_eq!(size_for(2560, 1440), (960, 540));
        assert_eq!(size_for(640, 480), (640, 480));
        // Odd sizes come out even, and nothing is ever under two.
        let (w, h) = size_for(3841, 2161);
        assert!(w % 2 == 0 && h % 2 == 0);
        assert_eq!(size_for(1, 1), (2, 2));
    }

    /// A proxy written from a file larger than HD is a quarter of it, is
    /// adopted by the pool, and serves a moving request while the paused
    /// one still reads the original.
    #[test]
    fn a_written_proxy_is_read_for_a_moving_picture_only() {
        use concat_core::frame::Frame;
        use concat_core::time::FrameRate;
        let dir = std::env::temp_dir().join(format!("concat-proxy-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let media = dir.join("big.mp4");
        {
            let mut encoder = Encoder::create(
                &media,
                2560,
                1440,
                FrameRate::THIRTY,
                &EncodeOptions {
                    preset: "ultrafast".to_owned(),
                    hardware: false,
                    ..EncodeOptions::default()
                },
            )
            .expect("encodes");
            for index in 0..6u8 {
                let mut frame = Frame::black(2560, 1440);
                frame.fill([index * 40, 20, 200, 255]);
                encoder.write_frame(&frame).expect("writes");
            }
            encoder.finish().expect("finishes");
        }
        let project = dir.join("project");
        let source = media.to_string_lossy().into_owned();
        assert!(
            ensure(&project, &source, 2560, 1440, None, false),
            "worth a proxy"
        );
        crate::scheduler().drain();
        let proxy = existing(&project, &source, None).expect("the proxy was written");
        let info = concat_media::probe(&proxy).expect("probes");
        let video = info.video.expect("has pictures");
        assert_eq!((video.width, video.height), (960, 540));
        let pool = crate::scheduler().pool();
        assert_eq!(
            pool.proxy_of(Path::new(&source)).as_deref(),
            Some(proxy.as_path())
        );
        // Second time round: nothing to write, still adopted.
        assert!(ensure(&project, &source, 2560, 1440, None, false));
        let time = FrameRate::THIRTY.time_of_frame(2);
        let moving = pool
            .frame(&concat_media::FrameRequest::new(&source, time, 480, 270).from_proxy(true))
            .expect("reads the proxy");
        assert_eq!((moving.width(), moving.height()), (480, 270));
        let paused = pool
            .frame(&concat_media::FrameRequest::new(&source, time, 480, 270))
            .expect("reads the original");
        assert_eq!((paused.width(), paused.height()), (480, 270));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_proxy_path_follows_the_file_and_changes_when_the_file_does() {
        let dir = std::env::temp_dir().join(format!("concat-proxy-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let media = dir.join("clip.mp4");
        std::fs::write(&media, b"one").expect("writes");
        let project = dir.join("project");
        let first = path_for(&project, &media.to_string_lossy(), None, false).expect("a path");
        assert!(first.starts_with(project.join("cache").join("proxy")));
        assert!(existing(&project, &media.to_string_lossy(), None).is_none());
        // Read as another range, the file is another proxy too: the copy
        // holds the corrected picture.
        let full = path_for(
            &project,
            &media.to_string_lossy(),
            Some(ColorRange::Full),
            false,
        )
        .expect("a path");
        assert_ne!(first, full, "a file read as full range is another proxy");
        std::fs::write(&media, b"one more byte").expect("writes");
        let second = path_for(&project, &media.to_string_lossy(), None, false).expect("a path");
        assert_ne!(first, second, "a changed file is another proxy");
        assert!(
            path_for(
                &project,
                &dir.join("missing.mp4").to_string_lossy(),
                None,
                false
            )
            .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sweep_keeps_what_is_named_and_what_is_being_written() {
        let scratch =
            std::env::temp_dir().join(format!("concat-proxy-sweep-{}", std::process::id()));
        let dir = scratch.join("cache").join("proxy");
        std::fs::create_dir_all(&dir).expect("a proxy folder");
        let kept = dir.join("1111111111111111.mp4");
        let stale = dir.join("2222222222222222.mp4");
        let busy = dir.join("3333333333333333.mp4");
        let partial = busy.with_extension("part.mp4");
        let abandoned = dir.join("4444444444444444.part.mp4");
        for file in [&kept, &stale, &busy, &partial, &abandoned] {
            std::fs::write(file, b"x").expect("writes");
        }
        writing()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(busy.clone());
        let keep: HashSet<PathBuf> = [kept.clone()].into_iter().collect();
        assert_eq!(sweep(&scratch, &keep), 2);
        assert!(!abandoned.is_file());
        assert!(kept.is_file() && busy.is_file() && partial.is_file());
        assert!(!stale.is_file());
        writing()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&busy);
        let _ = std::fs::remove_dir_all(&scratch);
    }
}
