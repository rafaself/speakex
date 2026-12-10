use super::capture::{cleanup_unstarted_recording, FinishedRecordingArtifact};
use super::{RecorderError, RecordingLimitReason};
use crate::recording_files::{write_wav_header, MAX_AUDIO_BYTES, WAV_HEADER_BYTES};
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{
    atomic::{AtomicU16, Ordering},
    Arc,
};
use std::time::Duration;

fn open_new_recording(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

use crate::live_preview::PreviewInput;

pub(super) struct WavFileWriter {
    file: File,
    sample_rate_hz: u32,
    channels: u16,
    frame_bytes: usize,
    max_pcm_bytes: usize,
    limit_reason: RecordingLimitReason,
    data_bytes_written: u32,
    input_peak: Arc<AtomicU16>,
    preview_input: Option<PreviewInput>,
}

impl WavFileWriter {
    pub(super) fn create(
        path: &Path,
        sample_rate_hz: u32,
        channels: u16,
        max_duration: Duration,
        input_peak: Arc<AtomicU16>,
    ) -> Result<Self, RecorderError> {
        let frame_bytes = usize::from(channels) * size_of::<i16>();
        if sample_rate_hz == 0 || frame_bytes == 0 {
            return Err(RecorderError::RecordingFileCreateFailed {
                path: path.to_path_buf(),
                message: "invalid WAV format".into(),
            });
        }
        let size_limit_frames = (MAX_AUDIO_BYTES - WAV_HEADER_BYTES) as usize / frame_bytes;
        let duration_limit_frames = u128::from(sample_rate_hz) * max_duration.as_nanos()
            / Duration::from_secs(1).as_nanos();
        let (max_frames, limit_reason) = if duration_limit_frames <= size_limit_frames as u128 {
            (
                duration_limit_frames as usize,
                RecordingLimitReason::Duration,
            )
        } else {
            (size_limit_frames, RecordingLimitReason::FileSize)
        };
        let mut file =
            open_new_recording(path).map_err(|error| RecorderError::RecordingFileCreateFailed {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?;
        if let Err(error) = write_wav_header(&mut file, sample_rate_hz, channels, 0) {
            drop(file);
            let error = RecorderError::RecordingFileCreateFailed {
                path: path.to_path_buf(),
                message: error.to_string(),
            };
            return Err(cleanup_unstarted_recording(path, error));
        }

        Ok(Self {
            file,
            sample_rate_hz,
            channels,
            frame_bytes,
            max_pcm_bytes: max_frames * frame_bytes,
            limit_reason,
            data_bytes_written: 0,
            input_peak,
            preview_input: None,
        })
    }

    pub(super) fn with_preview(mut self, preview_input: Option<PreviewInput>) -> Self {
        self.preview_input = preview_input;
        self
    }

    pub(super) fn write_samples(&mut self, samples: &[i16]) -> io::Result<()> {
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        self.write_pcm_bytes(&bytes)
    }

    pub(super) fn write_pcm_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        if !bytes.len().is_multiple_of(self.frame_bytes) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Incomplete recording frame",
            ));
        }
        // Count frames as well as wall time. A backend can send its buffered
        // startup audio before the capture timer starts.
        let remaining = self.max_pcm_bytes - self.data_bytes_written as usize;
        let bytes = &bytes[..bytes.len().min(remaining)];
        if bytes.is_empty() {
            return Ok(());
        }
        self.file.write_all(bytes)?;
        self.data_bytes_written += bytes.len() as u32;
        if let Some(input) = &self.preview_input {
            input.push(bytes, self.sample_rate_hz, self.channels);
        }
        let (samples, _) = bytes.as_chunks::<2>();
        if let Some(peak) = samples
            .iter()
            .map(|&sample| i16::from_le_bytes(sample).unsigned_abs())
            .max()
        {
            self.input_peak.fetch_max(peak, Ordering::Relaxed);
        }
        Ok(())
    }

    pub(super) fn at_limit(&self) -> bool {
        self.data_bytes_written as usize == self.max_pcm_bytes
    }

    pub(super) fn finish(
        self,
        path: &Path,
        duration_limit_reached: bool,
    ) -> Result<FinishedRecordingArtifact, RecorderError> {
        let limit_reason = if self.at_limit() {
            Some(self.limit_reason)
        } else {
            duration_limit_reached.then_some(RecordingLimitReason::Duration)
        };
        Ok(FinishedRecordingArtifact {
            file_size_bytes: self.finalize(path)?,
            limit_reason,
        })
    }

    pub(super) fn finalize(mut self, path: &Path) -> Result<u64, RecorderError> {
        self.file.seek(SeekFrom::Start(0)).map_err(|error| {
            RecorderError::RecordingFinalizeFailed {
                path: path.to_path_buf(),
                message: error.to_string(),
            }
        })?;
        write_wav_header(
            &mut self.file,
            self.sample_rate_hz,
            self.channels,
            self.data_bytes_written,
        )
        .and_then(|()| self.file.sync_data())
        .map_err(|error| RecorderError::RecordingFinalizeFailed {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;

        self.file
            .metadata()
            .map(|metadata| metadata.len())
            .map_err(|error| RecorderError::RecordingFinalizeFailed {
                path: path.to_path_buf(),
                message: error.to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_limit_writes_only_whole_frames_and_finalizes_a_playable_wave() {
        let directory = super::super::tests::TestDirectory::new("wav-size-limit");
        let path = directory.pending_recordings().join("recording-limit.wav");
        let mut writer =
            WavFileWriter::create(&path, 48_000, 3, Duration::from_secs(3600), Arc::default())
                .unwrap();
        assert!(writer.max_pcm_bytes.is_multiple_of(6));
        assert!(writer.max_pcm_bytes as u64 + WAV_HEADER_BYTES <= MAX_AUDIO_BYTES);
        writer.max_pcm_bytes = 12;

        writer.write_pcm_bytes(&[1; 6]).unwrap();
        assert!(!writer.at_limit());
        writer.write_pcm_bytes(&[2; 12]).unwrap();
        assert!(writer.at_limit());
        writer.write_pcm_bytes(&[3; 6]).unwrap();

        let artifact = writer.finish(&path, false).unwrap();
        assert_eq!(artifact.limit_reason, Some(RecordingLimitReason::FileSize));
        assert_eq!(artifact.file_size_bytes, WAV_HEADER_BYTES + 12);
        let (mut wave, _) = crate::recording_files::open_recording(&path).unwrap();
        wave.seek(SeekFrom::Start(WAV_HEADER_BYTES)).unwrap();
        let mut pcm = Vec::new();
        std::io::Read::read_to_end(&mut wave, &mut pcm).unwrap();
        assert_eq!(pcm, [1; 6].into_iter().chain([2; 6]).collect::<Vec<_>>());
    }

    #[test]
    fn pcm_duration_limit_bounds_audio_delivered_ahead_of_the_wall_timer() {
        let directory = super::super::tests::TestDirectory::new("wav-duration-limit");
        let path = directory.pending_recordings().join("recording-limit.wav");
        let mut writer =
            WavFileWriter::create(&path, 8000, 2, Duration::from_millis(1), Arc::default())
                .unwrap();
        writer.write_samples(&[1; 64]).unwrap();

        let artifact = writer.finish(&path, false).unwrap();
        assert_eq!(artifact.limit_reason, Some(RecordingLimitReason::Duration));
        assert_eq!(artifact.file_size_bytes, WAV_HEADER_BYTES + 8 * 2 * 2);
        assert!(crate::recording_files::open_recording(&path).is_ok());
    }
}
