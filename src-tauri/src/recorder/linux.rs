use super::capture::{
    cleanup_unstarted_recording, start_threaded_capture, CancelledRecordingArtifact,
    CaptureThreadCommand, CaptureThreadResult, StartRecordingRequest, StartedRecordingCapture,
    ThreadChannels,
};
use super::wav::WavFileWriter;
use super::{RecorderError, RecordingInputDevice};
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, RecvTimeoutError},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant};

const SOURCE_PREFIX: &str = "source::";
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 1;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(4);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

pub(super) struct LinuxAudioSource {
    name: String,
    description: String,
    is_default: bool,
}

pub(super) fn input_devices() -> Option<Vec<RecordingInputDevice>> {
    parec_command()?;
    list_linux_audio_sources().ok().map(|sources| {
        sources
            .into_iter()
            .map(|source| RecordingInputDevice {
                name: format!("{SOURCE_PREFIX}{}", source.name),
                label: source.description,
                is_default: source.is_default,
            })
            .collect()
    })
}

pub(super) fn select_source(selection: &str) -> Result<Option<LinuxAudioSource>, RecorderError> {
    let Some(name) = selection.strip_prefix(SOURCE_PREFIX) else {
        return Ok(None);
    };
    list_linux_audio_sources()?
        .into_iter()
        .find(|source| source.name == name)
        .map(Some)
        .ok_or_else(|| RecorderError::InputDeviceNotFound {
            name: name.to_owned(),
        })
}

fn parec_command() -> Option<PathBuf> {
    let candidates = std::env::var_os("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .map(|parent| parent.join("parec"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    candidates
        .into_iter()
        .chain([PathBuf::from("/run/host/usr/bin/parec")])
        .find(|path| path.is_file())
}

pub(super) fn start_capture(
    request: StartRecordingRequest,
    source: LinuxAudioSource,
) -> Result<StartedRecordingCapture, RecorderError> {
    start_threaded_capture(
        request,
        source.description,
        SAMPLE_RATE,
        CHANNELS,
        move |path, limit, channels| {
            run_capture(path, source.name, limit, channels);
        },
    )
}

fn capture_command(source: &str) -> Result<Command, RecorderError> {
    let program = parec_command().ok_or_else(|| RecorderError::AudioStreamStartFailed {
        device_name: source.into(),
        message: "parec is unavailable".into(),
    })?;
    let mut command = Command::new(program);
    command
        .env("LC_ALL", "C")
        .arg(format!("--device={source}"))
        .args([
            "--raw",
            "--verbose",
            "--format=s16le",
            "--rate=48000",
            "--channels=1",
            "--client-name=SpeakeX",
            "--stream-name=Microphone recording",
            "--latency-msec=100",
            "--property=node.dont-reconnect=true",
            "--property=node.dont-move=true",
            "--property=node.dont-fallback=true",
            "--property=state.restore-target=false",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command)
}

fn run_capture(path: PathBuf, source: String, limit: Duration, mut channels: ThreadChannels) {
    let stop_preview = channels
        .preview_input
        .as_ref()
        .map(|input| input.stop_on_source_change());
    let writer = match WavFileWriter::create(
        &path,
        SAMPLE_RATE,
        CHANNELS,
        limit,
        channels.input_peak.clone(),
    ) {
        Ok(writer) => writer.with_preview(channels.preview_input.take()),
        Err(error) => {
            let _ = channels.startup.send(Err(error));
            return;
        }
    };

    let mut child = match capture_command(&source).and_then(|mut command| {
        command
            .spawn()
            .map_err(|error| RecorderError::AudioStreamStartFailed {
                device_name: source.clone(),
                message: error.to_string(),
            })
    }) {
        Ok(child) => child,
        Err(error) => {
            drop(writer);
            let _ = channels
                .startup
                .send(Err(cleanup_unstarted_recording(&path, error)));
            return;
        }
    };

    let stdout = child.stdout.take().expect("parec stdout is piped");
    let stderr = child.stderr.take().expect("parec stderr is piped");
    let (first_packet, startup) = mpsc::sync_channel(1);
    let (route_check, verified_source) = mpsc::sync_channel(1);
    let source_changed = Arc::new(AtomicBool::new(false));
    let reader = thread::spawn(move || copy_pcm(stdout, writer, first_packet));
    let routing = thread::spawn({
        let expected = source.clone();
        let source_changed = source_changed.clone();
        move || {
            monitor_source(stderr, &expected, route_check, &source_changed, || {
                if let Some(stop) = &stop_preview {
                    stop();
                }
            })
        }
    });
    let startup_deadline = Instant::now() + STARTUP_TIMEOUT;
    let ready = startup.recv_timeout(STARTUP_TIMEOUT).is_ok()
        && verified_source
            .recv_timeout(startup_deadline.saturating_duration_since(Instant::now()))
            .is_ok_and(|matches| matches)
        && !source_changed.load(Ordering::Acquire);
    let outcome = if ready {
        if channels.startup.send(Ok(())).is_ok() {
            Some(monitor_capture(&channels, &reader, &source_changed, limit))
        } else {
            Some(Ok((CaptureThreadCommand::Cancel, false)))
        }
    } else {
        None
    };

    if let Err(error) = child.kill() {
        if error.kind() != io::ErrorKind::InvalidInput {
            eprintln!("failed to stop microphone capture process: {error}");
        }
    }
    if let Err(error) = child.wait() {
        eprintln!("failed to reap microphone capture process: {error}");
    }
    let writer = reader
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("Audio reader stopped unexpectedly")));

    let routing_failed = routing.join().is_err();
    let rerouted = source_changed.load(Ordering::Acquire) || routing_failed;

    let Some(outcome) = outcome else {
        drop(writer);
        let error = RecorderError::AudioStreamStartFailed {
            device_name: source,
            message: "the selected source did not deliver verified audio".into(),
        };
        let _ = channels
            .startup
            .send(Err(cleanup_unstarted_recording(&path, error)));
        return;
    };

    if rerouted {
        drop(writer);
        let result = crate::recording_files::remove_recording(&path)
            .map_err(|error| RecorderError::RecordingDeleteFailed { path, message: error.to_string() })
            .and(Err(RecorderError::AudioStreamFailure {
                message: "the audio server switched away from the selected source; the recording was discarded".into(),
            }));
        let _ = channels.result.send(result);
        return;
    }

    let result = match (outcome, writer) {
        (Ok((CaptureThreadCommand::Stop, limit_reached)), Ok(writer)) => writer
            .finish(&path, limit_reached)
            .map(CaptureThreadResult::Stopped),
        (Ok((CaptureThreadCommand::Cancel, _)), _) => {
            crate::recording_files::remove_recording(&path)
                .map(|()| {
                    CaptureThreadResult::Cancelled(CancelledRecordingArtifact {
                        deleted_audio_path: Some(path.clone()),
                    })
                })
                .map_err(|error| RecorderError::RecordingDeleteFailed {
                    path: path.clone(),
                    message: error.to_string(),
                })
        }
        (Err(_), Ok(writer)) if writer.at_limit() => {
            // The reader exits when it reaches a capture limit. A finished
            // reader otherwise indicates the input disconnected.
            writer
                .finish(&path, false)
                .map(CaptureThreadResult::Stopped)
        }
        (Err(error), Ok(writer)) => {
            // Keep a valid partial WAV available in the pending directory for recovery.
            if let Err(finalize_error) = writer.finalize(&path) {
                eprintln!("failed to finalize interrupted audio: {finalize_error}");
            }
            Err(error)
        }
        (_, Err(error)) => Err(RecorderError::AudioStreamFailure {
            message: error.to_string(),
        }),
    };
    let _ = channels.result.send(result);
}

fn monitor_capture(
    channels: &ThreadChannels,
    reader: &thread::JoinHandle<io::Result<WavFileWriter>>,
    source_changed: &AtomicBool,
    limit: Duration,
) -> Result<(CaptureThreadCommand, bool), RecorderError> {
    let deadline = Instant::now() + limit;
    loop {
        if reader.is_finished() || source_changed.load(Ordering::Acquire) {
            return Err(RecorderError::AudioStreamFailure {
                message: "the selected Linux audio source disconnected".into(),
            });
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok((CaptureThreadCommand::Stop, true));
        }
        match channels.control.recv_timeout(remaining.min(POLL_INTERVAL)) {
            Ok(command) => return Ok((command, false)),
            Err(RecvTimeoutError::Disconnected) => {
                return Ok((CaptureThreadCommand::Cancel, false))
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn monitor_source(
    mut diagnostics: impl Read,
    expected: &str,
    verified: mpsc::SyncSender<bool>,
    source_changed: &AtomicBool,
    stop_preview: impl Fn(),
) {
    let mut buffer = [0; 1024];
    let mut line = Vec::with_capacity(256);
    let mut oversized = false;
    loop {
        let read = match diagnostics.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => read,
            Err(_) => {
                source_changed.store(true, Ordering::Release);
                stop_preview();
                return;
            }
        };
        for byte in &buffer[..read] {
            if matches!(byte, b'\r' | b'\n') {
                if !oversized {
                    if let Some((device, initial)) = reported_source(&line) {
                        let correct_source = device == expected;
                        if !correct_source {
                            source_changed.store(true, Ordering::Release);
                            stop_preview();
                        }
                        if initial {
                            let _ = verified.try_send(correct_source);
                        }
                    }
                }
                line.clear();
                oversized = false;
            } else if line.len() < 1024 {
                line.push(*byte);
            } else {
                oversized = true;
            }
        }
    }
}

fn reported_source(line: &[u8]) -> Option<(&str, bool)> {
    let line = std::str::from_utf8(line).ok()?.trim();
    let (description, initial) = if let Some(value) = line.strip_prefix("Connected to device ") {
        (value, true)
    } else {
        (line.strip_prefix("Stream moved to device ")?, false)
    };
    let (device, _) = description.split_once(" (")?;
    Some((device, initial))
}

fn copy_pcm(
    mut input: impl Read,
    mut writer: WavFileWriter,
    first_packet: mpsc::SyncSender<()>,
) -> io::Result<WavFileWriter> {
    let mut buffer = [0u8; 8192];
    let mut remaining = 0;
    let mut started = false;
    loop {
        let read = input.read(&mut buffer[remaining..])?;
        if read == 0 {
            return Ok(writer);
        }
        let total = read + remaining;
        let aligned = total - total % 2;
        writer.write_pcm_bytes(&buffer[..aligned])?;
        if !started && aligned > 0 {
            let _ = first_packet.try_send(());
            started = true;
        }
        if writer.at_limit() {
            return Ok(writer);
        }
        remaining = total - aligned;
        if remaining != 0 {
            buffer[0] = buffer[aligned];
        }
    }
}

fn list_linux_audio_sources() -> Result<Vec<LinuxAudioSource>, RecorderError> {
    let listing = pactl_output(&["list", "sources"])?;
    let default_source_name = pactl_output(&["get-default-source"]).unwrap_or_default();
    let mut sources = listing
        .split("Source #")
        .skip(1)
        .filter_map(|block| parse_linux_audio_source(block, default_source_name.trim()))
        .collect::<Vec<_>>();

    sources.sort_by(|left, right| {
        right
            .is_default
            .cmp(&left.is_default)
            .then_with(|| {
                linux_source_priority(&left.name).cmp(&linux_source_priority(&right.name))
            })
            .then_with(|| left.description.cmp(&right.description))
    });

    Ok(sources)
}

fn parse_linux_audio_source(block: &str, default_source_name: &str) -> Option<LinuxAudioSource> {
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;

    for line in block.lines() {
        let trimmed = line.trim();

        if let Some(value) = trimmed.strip_prefix("Name: ") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = trimmed.strip_prefix("Description: ") {
            description = Some(value.trim().to_string());
        }
    }

    let name = name?;
    if name.ends_with(".monitor") {
        return None;
    }

    Some(LinuxAudioSource {
        is_default: name == default_source_name,
        description: description.unwrap_or_else(|| name.clone()),
        name,
    })
}

fn linux_source_priority(source_name: &str) -> u8 {
    if source_name.starts_with("alsa_input.") {
        return 0;
    }

    if source_name.starts_with("bluez_input.") {
        return 1;
    }

    2
}

fn pactl_output(args: &[&str]) -> Result<String, RecorderError> {
    let output =
        run_pactl(args).map_err(|message| RecorderError::SystemAudioQueryFailed { message })?;

    if !output.status.success() {
        return Err(RecorderError::SystemAudioQueryFailed {
            message: command_output_message(&output.stdout, &output.stderr),
        });
    }

    String::from_utf8(output.stdout).map_err(|error| RecorderError::SystemAudioQueryFailed {
        message: error.to_string(),
    })
}

fn run_pactl(args: &[&str]) -> Result<Output, String> {
    let direct_attempt = Command::new("pactl").env("LC_ALL", "C").args(args).output();

    match direct_attempt {
        Ok(output) => return Ok(output),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.to_string()),
        Err(_) => {}
    }

    let host_path_attempt = Command::new("/run/host/usr/bin/pactl")
        .env("LC_ALL", "C")
        .args(args)
        .output();

    match host_path_attempt {
        Ok(output) => return Ok(output),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.to_string()),
        Err(_) => {}
    }

    Err("unable to locate pactl".into())
}

fn command_output_message(stdout: &[u8], stderr: &[u8]) -> String {
    let stderr_output = String::from_utf8_lossy(stderr).trim().to_string();
    if !stderr_output.is_empty() {
        return stderr_output;
    }

    let stdout_output = String::from_utf8_lossy(stdout).trim().to_string();
    if !stdout_output.is_empty() {
        return stdout_output;
    }

    "command exited unsuccessfully".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn source_listing_keeps_device_identity_and_excludes_output_monitors() {
        let input = parse_linux_audio_source(
            "\n Name: alsa_input.device\n Description: USB Mic\n",
            "alsa_input.device",
        )
        .unwrap();
        assert_eq!(input.name, "alsa_input.device");
        assert_eq!(input.description, "USB Mic");
        assert!(input.is_default);
        assert!(parse_linux_audio_source("Name: alsa_output.device.monitor", "").is_none());
    }

    #[test]
    fn rejects_audio_after_pulseaudio_reports_a_different_source() {
        let diagnostics = b"Connected to device selected (index: 42, suspended: no).\nTime: 0.4 sec.\rStream moved to device fallback (41, not suspended).\n";
        let (route_check, verified) = mpsc::sync_channel(1);
        let source_changed = AtomicBool::new(false);
        let preview_stopped = AtomicBool::new(false);

        monitor_source(
            diagnostics.as_slice(),
            "selected",
            route_check,
            &source_changed,
            || preview_stopped.store(true, Ordering::Relaxed),
        );

        assert!(verified.try_recv().unwrap());
        assert!(source_changed.load(Ordering::Acquire));
        assert!(preview_stopped.load(Ordering::Relaxed));
    }

    #[test]
    fn pcm_capture_preserves_samples_split_across_reads() {
        struct ByteReader(std::io::Cursor<Vec<u8>>);
        impl Read for ByteReader {
            fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
                self.0.read(&mut output[..1])
            }
        }

        let path =
            std::env::temp_dir().join(format!("speakex-pcm-reader-{}.wav", std::process::id()));
        let peak = Arc::default();
        let writer = WavFileWriter::create(
            &path,
            SAMPLE_RATE,
            CHANNELS,
            Duration::from_secs(1),
            Arc::clone(&peak),
        )
        .unwrap();
        let (first_packet, ready) = mpsc::sync_channel(1);
        let writer = copy_pcm(
            ByteReader(std::io::Cursor::new(vec![1, 2, 3, 4, 5])),
            writer,
            first_packet,
        )
        .unwrap();
        assert!(ready.try_recv().is_ok());
        assert_eq!(writer.finalize(&path).unwrap(), 48);
        assert_eq!(&fs::read(&path).unwrap()[44..], &[1, 2, 3, 4]);
        assert_eq!(peak.load(Ordering::Relaxed), 1027);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    #[ignore = "requires a private PulseAudio-compatible server with speakex_test_selected"]
    fn captures_selected_linux_source_without_changing_default() {
        let initial_default = pactl_output(&["get-default-source"]).unwrap();
        assert_ne!(initial_default.trim(), "speakex_test_selected");
        let source = select_source("source::speakex_test_selected")
            .unwrap()
            .unwrap();
        let root =
            std::env::temp_dir().join(format!("speakex-linux-capture-{}", std::process::id()));
        let recordings_dir = crate::recording_files::prepare_recording_directory(&root).unwrap();
        let start = |source, number| {
            start_capture(
                StartRecordingRequest {
                    session_id: format!("recording-test-{number}"),
                    recordings_dir: recordings_dir.clone(),
                    selected_device_name: "source::speakex_test_selected".into(),
                    max_duration: Duration::from_secs(2),
                    live_preview: None,
                },
                source,
            )
            .unwrap()
        };

        let sources = pactl_output(&["list", "short", "sources"]).unwrap();
        let selected_index = sources
            .lines()
            .find_map(|line| {
                let mut fields = line.split_whitespace();
                let index = fields.next()?;
                (fields.next()? == "speakex_test_selected").then_some(index)
            })
            .unwrap();
        let cancelled = start(source, 1);
        let streams = pactl_output(&["list", "short", "source-outputs"]).unwrap();
        assert!(streams
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(selected_index)));
        assert_eq!(
            pactl_output(&["get-default-source"]).unwrap(),
            initial_default
        );
        assert!(cancelled.audio_path.is_file());
        cancelled.runtime.cancel().unwrap();
        assert!(!cancelled.audio_path.exists());

        let source = select_source("source::speakex_test_selected")
            .unwrap()
            .unwrap();
        let stopped = start(source, 2);
        let artifact = stopped.runtime.finish().unwrap();
        assert!(artifact.file_size_bytes > 44);
        assert_eq!(
            crate::recording_files::open_recording(&stopped.audio_path)
                .unwrap()
                .1,
            artifact.file_size_bytes
        );
        assert_eq!(
            pactl_output(&["get-default-source"]).unwrap(),
            initial_default
        );
        if let Ok(module) = std::env::var("SPEAKEX_TEST_SELECTED_MODULE") {
            let source = select_source("source::speakex_test_selected")
                .unwrap()
                .unwrap();
            let interrupted = start(source, 3);
            let mut runtime = interrupted.runtime;
            pactl_output(&["unload-module", &module]).unwrap();
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                if let Err(RecorderError::AudioStreamFailure { .. }) = runtime.poll_completion() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "recording must stop when its source disconnects"
                );
                thread::sleep(Duration::from_millis(25));
            }
            if std::env::var_os("SPEAKEX_TEST_EXPECT_REROUTE").is_some() {
                assert!(!interrupted.audio_path.exists());
            } else {
                assert!(crate::recording_files::open_recording(&interrupted.audio_path).is_ok());
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}
