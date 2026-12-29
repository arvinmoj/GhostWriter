//! Microphone capture for dictation. Audio stays in memory and is never logged.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;
use thiserror::Error;

/// Rate of the samples handed to the speech engine.
pub const SAMPLE_RATE: u32 = 16_000;

/// Appends interleaved frames to `mono`, averaging the channels, until it
/// holds `cap` samples.
fn push_mono<T>(mono: &mut Vec<f32>, interleaved: &[T], channels: usize, cap: usize)
where
    T: Sample,
    f32: FromSample<T>,
{
    let room = cap.saturating_sub(mono.len());
    mono.extend(
        interleaved
            .chunks_exact(channels)
            .take(room)
            .map(|frame| frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / channels as f32),
    );
}

/// Resamples mono audio to 16 kHz, filtering out what would alias.
fn to_16k(mono: Vec<f32>, rate: u32) -> Result<Vec<f32>, String> {
    if rate == SAMPLE_RATE || mono.is_empty() {
        return Ok(mono);
    }
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        SAMPLE_RATE as usize,
        1024,
        1,
        FixedSync::Both,
    )
    .map_err(|e| e.to_string())?;
    let input = InterleavedSlice::new(&mono, 1, mono.len()).map_err(|e| e.to_string())?;
    let output = resampler
        .process_all(&input, mono.len(), None)
        .map_err(|e| e.to_string())?;
    Ok(output.take_data())
}

/// The longest recording kept in memory.
const MAX_SECONDS: usize = 5 * 60;

/// How long opening the device may take.
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);

/// How often to check that the source being recorded still exists.
const UNPLUG_CHECK: Duration = Duration::from_millis(500);

/// An open microphone, closed by dropping it.
trait Input {
    /// Whether the source has gone away without the stream reporting it.
    fn unplugged(&mut self) -> bool {
        false
    }
}

/// The sound server moves a stream to another source, such as the speakers'
/// monitor, when its own disappears, and cpal does not pass that on.
struct DefaultInput {
    _stream: cpal::Stream,
    host: cpal::Host,
    source: cpal::DeviceId,
}

impl Input for DefaultInput {
    fn unplugged(&mut self) -> bool {
        is_sound_server(&self.host) && self.host.device_by_id(&self.source).is_none()
    }
}

/// Whether cpal talks to PulseAudio (or PipeWire's stand-in for it).
fn is_sound_server(host: &cpal::Host) -> bool {
    #[cfg(target_os = "linux")]
    return host.id() == cpal::HostId::PulseAudio;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = host;
        false
    }
}

#[derive(Debug, Clone, PartialEq, Error)]
pub enum AudioError {
    #[error("Microphone not found: connect one and check the system sound settings")]
    NotFound,
    #[error("Microphone disconnected while recording")]
    Disconnected,
    #[error("Microphone permission denied: allow GhostWriter to use it in the system settings")]
    PermissionDenied,
    #[error("Microphone error: {0}")]
    Failed(String),
}

fn open_error(e: cpal::Error) -> AudioError {
    match e.kind() {
        ErrorKind::DeviceNotAvailable => AudioError::NotFound,
        ErrorKind::PermissionDenied => AudioError::PermissionDenied,
        _ => AudioError::Failed(e.to_string()),
    }
}

#[derive(Default)]
struct Captured {
    mono: Vec<f32>,
    full: bool,
    error: Option<AudioError>,
}

/// Where the stream's callbacks put audio and errors.
#[derive(Clone)]
struct Sink {
    captured: Arc<Mutex<Captured>>,
    close: mpsc::Sender<()>,
}

impl Sink {
    fn lock(&self) -> MutexGuard<'_, Captured> {
        self.captured.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push<T>(&self, interleaved: &[T], channels: usize, rate: u32)
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let cap = MAX_SECONDS * rate as usize;
        let mut captured = self.lock();
        push_mono(&mut captured.mono, interleaved, channels, cap);
        if !captured.full && captured.mono.len() >= cap {
            captured.full = true;
            log::info!("Recording reached the {} s limit", MAX_SECONDS);
            let _ = self.close.send(());
        }
    }

    fn fail(&self, e: cpal::Error) {
        let error = match e.kind() {
            // The stream keeps running after these.
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {
                log::warn!("Microphone stream: {}", e);
                return;
            }
            ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
                AudioError::Disconnected
            }
            _ => open_error(e),
        };
        let mut captured = self.lock();
        if !captured.full && captured.error.is_none() {
            log::error!("{}", error);
            captured.error = Some(error);
            let _ = self.close.send(());
        }
    }
}

/// A recording in progress. The microphone is closed by `stop`, by dropping
/// this, on a stream error and at the length limit.
pub struct Recording {
    captured: Arc<Mutex<Captured>>,
    close: mpsc::Sender<()>,
    /// Owns the stream; returns its sample rate once the stream is closed.
    thread: Option<thread::JoinHandle<u32>>,
}

/// Opens the default input device and starts recording. Blocks while the
/// device opens, for at most `OPEN_TIMEOUT`.
pub fn start() -> Result<Recording, AudioError> {
    static OPENING: AtomicBool = AtomicBool::new(false);
    Recording::open_within(OPEN_TIMEOUT, &OPENING, open_default_input)
}

impl Recording {
    /// `open` returns a running stream, which is dropped to close it, and the
    /// rate it delivers. With no source, PipeWire's ALSA plugin never returns
    /// from opening, so a slow `open` counts as no microphone. `opening` stays
    /// set while such an open is stuck, to avoid stacking up more of them.
    fn open_within<S: Input + 'static>(
        timeout: Duration,
        opening: &'static AtomicBool,
        open: impl FnOnce(Sink) -> Result<(S, u32), AudioError> + Send + 'static,
    ) -> Result<Self, AudioError> {
        if opening.swap(true, Ordering::SeqCst) {
            return Err(AudioError::NotFound);
        }
        let captured = Arc::new(Mutex::new(Captured::default()));
        let (close, closed) = mpsc::channel();
        let sink = Sink {
            captured: captured.clone(),
            close: close.clone(),
        };
        let watch = sink.clone();
        let (report, result) = mpsc::sync_channel(0);
        // A stream cannot be dropped from its own callbacks, so a thread owns
        // it and waits to be told to close it.
        let thread = thread::spawn(move || match open(sink) {
            Ok((mut stream, rate)) => {
                // Fails if the caller has stopped waiting.
                if report.send(Ok(())).is_ok() {
                    opening.store(false, Ordering::SeqCst);
                    while closed.recv_timeout(UNPLUG_CHECK) == Err(RecvTimeoutError::Timeout) {
                        if stream.unplugged() {
                            watch.fail(ErrorKind::DeviceNotAvailable.into());
                            break;
                        }
                    }
                    drop(stream);
                } else {
                    drop(stream);
                    opening.store(false, Ordering::SeqCst);
                }
                rate
            }
            Err(e) => {
                opening.store(false, Ordering::SeqCst);
                let _ = report.send(Err(e));
                0
            }
        });
        result.recv_timeout(timeout).map_err(|e| match e {
            RecvTimeoutError::Timeout => AudioError::NotFound,
            RecvTimeoutError::Disconnected => {
                opening.store(false, Ordering::SeqCst);
                AudioError::Failed("the recording thread stopped".into())
            }
        })??;
        Ok(Self {
            captured,
            close,
            thread: Some(thread),
        })
    }

    /// Closes the microphone and returns the audio as 16 kHz mono.
    pub fn stop(mut self) -> Result<Vec<f32>, AudioError> {
        let rate = self
            .close_stream()
            .ok_or_else(|| AudioError::Failed("the recording thread stopped".into()))?;
        let mut captured = self.captured.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(error) = captured.error.take() {
            return Err(error);
        }
        let samples =
            to_16k(std::mem::take(&mut captured.mono), rate).map_err(AudioError::Failed)?;
        log::info!(
            "Recorded {:.1} s of audio",
            samples.len() as f32 / SAMPLE_RATE as f32
        );
        Ok(samples)
    }

    fn close_stream(&mut self) -> Option<u32> {
        let _ = self.close.send(());
        self.thread.take()?.join().ok()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.close_stream();
    }
}

/// PulseAudio and PipeWire offer what the speakers play as a capture source,
/// and make it the default when there is no microphone.
fn is_monitor(source: &str) -> bool {
    source.ends_with(".monitor")
}

fn open_default_input(sink: Sink) -> Result<(DefaultInput, u32), AudioError> {
    let host = cpal::default_host();
    let device = host.default_input_device().ok_or(AudioError::NotFound)?;
    let source = device.id().map_err(open_error)?;
    log::info!("Default input: {}", source);
    if is_monitor(source.id()) {
        return Err(AudioError::NotFound);
    }
    let supported = device.default_input_config().map_err(open_error)?;
    let mut config = supported.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    // The sound server's default is 2 s per block, which delays the start and
    // loses the end of the recording. 50 ms also exceeds the usual PipeWire
    // block: cpal lets the server drop anything larger than this.
    if is_sound_server(&host) {
        config.buffer_size = cpal::BufferSize::Fixed(rate / 20);
    }

    macro_rules! input_stream {
        ($sample:ty) => {{
            let errors = sink.clone();
            device.build_input_stream(
                config,
                move |data: &[$sample], _: &_| sink.push(data, channels, rate),
                move |e| errors.fail(e),
                None,
            )
        }};
    }
    let stream = match supported.sample_format() {
        SampleFormat::I8 => input_stream!(i8),
        SampleFormat::I16 => input_stream!(i16),
        SampleFormat::I24 => input_stream!(cpal::I24),
        SampleFormat::I32 => input_stream!(i32),
        SampleFormat::I64 => input_stream!(i64),
        SampleFormat::U8 => input_stream!(u8),
        SampleFormat::U16 => input_stream!(u16),
        SampleFormat::U24 => input_stream!(cpal::U24),
        SampleFormat::U32 => input_stream!(u32),
        SampleFormat::U64 => input_stream!(u64),
        SampleFormat::F32 => input_stream!(f32),
        SampleFormat::F64 => input_stream!(f64),
        other => {
            return Err(AudioError::Failed(format!(
                "unsupported sample format {other}"
            )))
        }
    }
    .map_err(open_error)?;
    stream.play().map_err(open_error)?;
    log::info!(
        "Microphone open: {} Hz, {} channel(s), {}",
        rate,
        channels,
        supported.sample_format()
    );
    let input = DefaultInput {
        _stream: stream,
        host,
        source,
    };
    Ok((input, rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    use std::time::Instant;

    /// Stands in for the hardware stream; dropping it closes the microphone.
    struct FakeStream(Arc<AtomicBool>);

    impl Input for FakeStream {}

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    /// A stream whose source has gone away.
    struct Unplugged(Arc<AtomicBool>);

    impl Input for Unplugged {
        fn unplugged(&mut self) -> bool {
            true
        }
    }

    impl Drop for Unplugged {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    /// `open_within` with a flag of its own, so tests can run in parallel.
    fn open_now<S: Input + 'static>(
        open: impl FnOnce(Sink) -> Result<(S, u32), AudioError> + Send + 'static,
    ) -> Result<Recording, AudioError> {
        let opening = Box::leak(Box::new(AtomicBool::new(false)));
        Recording::open_within(Duration::from_secs(5), opening, open)
    }

    /// A recording fed by `feed`, and whether its microphone is open.
    fn fake(feed: impl FnOnce(&Sink) + Send + 'static) -> (Recording, Arc<AtomicBool>) {
        let open = Arc::new(AtomicBool::new(false));
        let flag = open.clone();
        let recording = open_now(move |sink| {
            flag.store(true, Ordering::SeqCst);
            let stream = FakeStream(flag);
            feed(&sink);
            Ok((stream, SAMPLE_RATE))
        })
        .unwrap();
        (recording, open)
    }

    fn sleep_until(done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn closes(open: &AtomicBool) -> bool {
        sleep_until(|| !open.load(Ordering::SeqCst));
        !open.load(Ordering::SeqCst)
    }

    #[test]
    fn the_microphone_is_open_from_start_until_stop_returns() {
        let (recording, open) = fake(|sink| sink.push(&[0.25f32; 4], 2, SAMPLE_RATE));
        assert!(open.load(Ordering::SeqCst));
        assert_eq!(recording.stop().unwrap(), [0.25, 0.25]);
        assert!(!open.load(Ordering::SeqCst));
    }

    #[test]
    fn dropping_a_recording_closes_the_microphone() {
        let (recording, open) = fake(|_| {});
        drop(recording);
        assert!(!open.load(Ordering::SeqCst));
    }

    #[test]
    fn a_device_that_never_finishes_opening_is_not_found_and_is_closed_later() {
        static OPENING: AtomicBool = AtomicBool::new(false);
        let open = Arc::new(AtomicBool::new(false));
        let flag = open.clone();
        let (release, held) = mpsc::channel::<()>();
        let timeout = Duration::from_millis(50);
        let result = Recording::open_within(timeout, &OPENING, move |_| {
            let _ = held.recv();
            flag.store(true, Ordering::SeqCst);
            Ok((FakeStream(flag), SAMPLE_RATE))
        });
        assert_eq!(result.err(), Some(AudioError::NotFound));

        // While that open is stuck, another attempt must not pile up behind it.
        let second =
            Recording::open_within(timeout, &OPENING, |_| -> Result<(FakeStream, u32), _> {
                panic!("opened while an earlier open was still stuck")
            });
        assert_eq!(second.err(), Some(AudioError::NotFound));

        // The backend only now finishes opening.
        release.send(()).unwrap();
        sleep_until(|| !OPENING.load(Ordering::SeqCst));
        assert!(!open.load(Ordering::SeqCst), "late stream was left open");
        assert_eq!(Arc::strong_count(&open), 1, "late stream was not dropped");
        assert!(!OPENING.load(Ordering::SeqCst));
    }

    #[test]
    fn a_source_that_disappears_closes_the_microphone_and_fails_stop() {
        let open = Arc::new(AtomicBool::new(true));
        let flag = open.clone();
        let recording = open_now(move |_| Ok((Unplugged(flag), SAMPLE_RATE))).unwrap();
        assert!(closes(&open), "still open after the source went away");
        assert_eq!(recording.stop(), Err(AudioError::Disconnected));
    }

    #[test]
    fn a_monitor_of_the_speakers_is_not_a_microphone() {
        assert!(is_monitor("alsa_output.pci-0000.stereo.monitor"));
        assert!(is_monitor("auto_null.monitor"));
        assert!(!is_monitor("alsa_input.pci-0000.stereo"));
        assert!(!is_monitor("default"));
    }

    #[test]
    fn a_failure_to_open_is_returned_by_start() {
        let result = open_now(|_| Err::<(FakeStream, u32), _>(AudioError::NotFound));
        assert_eq!(result.err(), Some(AudioError::NotFound));
    }

    #[test]
    fn the_cap_closes_the_microphone_and_keeps_five_minutes() {
        let (recording, open) = fake(|sink| {
            let second = vec![0.1f32; SAMPLE_RATE as usize];
            for _ in 0..301 {
                sink.push(&second, 1, SAMPLE_RATE);
            }
            // An unplug after the cap must not lose the audio.
            sink.fail(ErrorKind::DeviceNotAvailable.into());
        });
        assert!(closes(&open), "still open after the cap");
        assert_eq!(recording.stop().unwrap().len(), 300 * SAMPLE_RATE as usize);
    }

    #[test]
    fn an_unplugged_device_closes_the_microphone_and_fails_stop() {
        let (recording, open) = fake(|sink| sink.fail(ErrorKind::DeviceNotAvailable.into()));
        assert!(closes(&open), "still open after the device went away");
        assert_eq!(recording.stop(), Err(AudioError::Disconnected));
    }

    #[test]
    fn recoverable_stream_warnings_do_not_stop_recording() {
        let (recording, open) = fake(|sink| {
            sink.fail(ErrorKind::Xrun.into());
            sink.fail(ErrorKind::DeviceChanged.into());
            sink.fail(ErrorKind::RealtimeDenied.into());
            sink.push(&[0.5f32], 1, SAMPLE_RATE);
        });
        assert!(open.load(Ordering::SeqCst));
        assert_eq!(recording.stop().unwrap(), [0.5]);
    }

    #[test]
    fn open_errors_are_distinct_and_each_is_classified() {
        for (kind, title) in [
            (ErrorKind::DeviceNotAvailable, "No microphone"),
            (ErrorKind::PermissionDenied, "Microphone permission denied"),
            (ErrorKind::DeviceBusy, "Microphone error"),
            (ErrorKind::UnsupportedConfig, "Microphone error"),
        ] {
            let err = open_error(kind.into()).to_string();
            assert_eq!(crate::notify::classify(&err).0, title, "{err}");
        }
        let err = AudioError::Disconnected.to_string();
        assert_eq!(crate::notify::classify(&err).0, "Microphone disconnected");
    }

    /// One second of a half-scale tone, interleaved, the same in every channel.
    fn tone<T: Sample + FromSample<f32>>(hz: f32, rate: u32, channels: usize) -> Vec<T> {
        (0..rate as usize)
            .flat_map(|i| {
                let s = 0.5 * (TAU * hz * i as f32 / rate as f32).sin();
                std::iter::repeat_n(T::from_sample(s), channels)
            })
            .collect()
    }

    /// RMS away from the edges, where the filter is settling.
    fn rms(samples: &[f32]) -> f32 {
        let mid = &samples[1_000..samples.len() - 1_000];
        (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt()
    }

    fn convert<T>(hz: f32, rate: u32, channels: usize) -> Vec<f32>
    where
        T: Sample + FromSample<f32>,
        f32: FromSample<T>,
    {
        let mut mono = Vec::new();
        push_mono(
            &mut mono,
            &tone::<T>(hz, rate, channels),
            channels,
            usize::MAX,
        );
        to_16k(mono, rate).unwrap()
    }

    fn assert_speech_band_tone<T>()
    where
        T: Sample + FromSample<f32>,
        f32: FromSample<T>,
    {
        for rate in [44_100, 48_000] {
            for channels in [1, 2] {
                let out = convert::<T>(1_000.0, rate, channels);
                assert_eq!(out.len(), 16_000, "{rate} Hz, {channels} ch");
                // 0.5 amplitude is 0.354 RMS.
                assert!((rms(&out) - 0.3536).abs() < 0.01, "{}", rms(&out));
                let crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
                assert!((998..=1001).contains(&crossings.count()), "pitch changed");
            }
        }
    }

    #[test]
    fn float_and_integer_formats_become_16k_mono() {
        assert_speech_band_tone::<f32>();
        assert_speech_band_tone::<i16>();
        assert_speech_band_tone::<i32>();
        assert_speech_band_tone::<u16>();
    }

    #[test]
    fn stereo_channels_are_averaged() {
        let mut mono = Vec::new();
        push_mono(&mut mono, &[0.8f32, 0.2, -0.4, -0.6], 2, usize::MAX);
        assert_eq!(mono, [0.5, -0.5]);
    }

    #[test]
    fn tones_above_8_khz_are_filtered_out_instead_of_aliasing() {
        for rate in [44_100, 48_000] {
            for hz in [9_000.0, 12_000.0, 20_000.0] {
                let out = convert::<f32>(hz, rate, 2);
                // At least 40 dB below the input.
                assert!(rms(&out) < 0.0035, "{hz} Hz at {rate}: {}", rms(&out));
            }
        }
    }

    #[test]
    fn audio_already_at_16k_and_empty_audio_pass_through() {
        assert_eq!(to_16k(vec![0.1, 0.2], SAMPLE_RATE).unwrap(), [0.1, 0.2]);
        assert!(to_16k(Vec::new(), 48_000).unwrap().is_empty());
    }
}
