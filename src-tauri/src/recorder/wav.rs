use super::capture::cleanup_unstarted_recording;
use super::RecorderError;
use crate::recording_files::{write_wav_header, MAX_AUDIO_BYTES};
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{
    atomic::{AtomicU16, Ordering},
    Arc,
};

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
    data_bytes_written: u32,
    input_peak: Arc<AtomicU16>,
    preview_input: Option<PreviewInput>,
}

impl WavFileWriter {
    pub(super) fn create(
        path: &Path,
        sample_rate_hz: u32,
        channels: u16,
        input_peak: Arc<AtomicU16>,
    ) -> Result<Self, RecorderError> {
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
        let total = u64::from(self.data_bytes_written) + bytes.len() as u64;
        if total + 44 > MAX_AUDIO_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Recording exceeds size limit",
            ));
        }
        self.file.write_all(bytes)?;
        self.data_bytes_written = total as u32;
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
