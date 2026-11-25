use crate::recording_files::{open_recording, write_wav_header, WAV_HEADER_BYTES};
use std::io::{self, BufReader, Read};
use std::path::Path;

const MAX_FILE_BYTES: u64 = 24_999_000;
const UPLOAD_RATE_HZ: u32 = 12_000;

pub(super) fn prepare(path: &Path) -> io::Result<Vec<u8>> {
    let (file, size) = open_recording(path)?;
    if size <= MAX_FILE_BYTES {
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(size).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        return Ok(bytes);
    }

    // Only the upload copy is downmixed and resampled. The source is opened read-only.
    prepare_mono_wav(BufReader::new(file), size)
}

fn prepare_mono_wav(mut recording: impl Read, size: u64) -> io::Result<Vec<u8>> {
    let mut header = [0; WAV_HEADER_BYTES as usize];
    recording.read_exact(&mut header)?;
    let channels = u16::from_le_bytes([header[22], header[23]]);
    let source_rate = u32::from_le_bytes(header[24..28].try_into().unwrap());
    let frame_bytes = usize::from(channels) * 2;
    if frame_bytes == 0 || source_rate == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let frame_count = (size - WAV_HEADER_BYTES) / frame_bytes as u64;
    let output_rate = source_rate.min(UPLOAD_RATE_HZ);
    let output_samples = (frame_count * u64::from(output_rate)).div_ceil(u64::from(source_rate));
    let output_bytes = output_samples * 2;
    if output_bytes + WAV_HEADER_BYTES > MAX_FILE_BYTES {
        return Err(io::Error::other(
            "The prepared recording exceeds the upload limit.",
        ));
    }

    let mut output = Vec::with_capacity((WAV_HEADER_BYTES + output_bytes) as usize);
    write_wav_header(&mut output, output_rate, 1, output_bytes as u32)?;

    let mut frames = vec![0; (64 * 1024 / frame_bytes).max(1) * frame_bytes];
    let mut remaining = frame_count;
    let mut weight_used = 0;
    let mut sum = 0i64;
    while remaining > 0 {
        let batch_size = remaining.min((frames.len() / frame_bytes) as u64) as usize;
        let batch = &mut frames[..batch_size * frame_bytes];
        recording.read_exact(batch)?;
        for frame in batch.chunks_exact(frame_bytes) {
            let (samples, _) = frame.as_chunks::<2>();
            let mono = samples
                .iter()
                .map(|&sample| i64::from(i16::from_le_bytes(sample)))
                .sum::<i64>()
                / i64::from(channels);

            // Average samples over each output frame. Integer weights handle fractional rates.
            let weight = output_rate.min(source_rate - weight_used);
            sum += mono * i64::from(weight);
            weight_used += weight;
            if weight_used == source_rate {
                let averaged = (sum / i64::from(source_rate)) as i16;
                output.extend_from_slice(&averaged.to_le_bytes());
                weight_used = output_rate - weight;
                sum = mono * i64::from(weight_used);
            }
        }
        remaining -= batch_size as u64;
    }
    if weight_used > 0 {
        let averaged = (sum / i64::from(weight_used)) as i16;
        output.extend_from_slice(&averaged.to_le_bytes());
    }

    Ok(output)
}

/// Split a prepared PCM recording on whole sample frames and give each segment a WAV header.
pub(super) fn wav_segments(
    recording: &[u8],
    seconds: u32,
) -> io::Result<impl Iterator<Item = io::Result<Vec<u8>>> + '_> {
    let header_len = WAV_HEADER_BYTES as usize;
    let (header, samples) = recording
        .split_at_checked(header_len)
        .ok_or(io::ErrorKind::InvalidData)?;
    let channels = u16::from_le_bytes([header[22], header[23]]);
    let sample_rate = u32::from_le_bytes(header[24..28].try_into().unwrap());
    let frame_bytes = usize::from(channels) * 2;
    let segment_bytes = (sample_rate as usize)
        .checked_mul(seconds as usize)
        .and_then(|frames| frames.checked_mul(frame_bytes))
        .filter(|&bytes| bytes > 0)
        .ok_or(io::ErrorKind::InvalidData)?;
    // A 15-minute capture may contain a short final partial segment.
    let max_segments = (15 * 60u32).div_ceil(seconds) as usize + 1;
    if samples.is_empty()
        || !samples.len().is_multiple_of(frame_bytes)
        || samples.len().div_ceil(segment_bytes) > max_segments
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(samples.chunks(segment_bytes).map(move |segment| {
        let mut wav = Vec::with_capacity(header_len + segment.len());
        write_wav_header(&mut wav, sample_rate, channels, segment.len() as u32)?;
        wav.extend_from_slice(segment);
        Ok(wav)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;

    #[test]
    fn prepares_a_full_length_stereo_capture_without_modifying_the_original() {
        let directory =
            std::env::temp_dir().join(format!("speakex-openai-audio-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let directory = directory.canonicalize().unwrap();
        let path = directory.join("recording-long.wav");
        let source_bytes = 900 * 48_000 * 4;
        let mut file = File::create(&path).unwrap();
        write_wav_header(&mut file, 48_000, 2, source_bytes).unwrap();
        // A sparse, silent WAV exercises the real length without committing a large fixture.
        file.set_len(u64::from(source_bytes) + WAV_HEADER_BYTES)
            .unwrap();
        drop(file);

        let prepared = prepare(&path).unwrap();
        assert_eq!(prepared.len(), 21_600_044);
        assert_eq!(&prepared[22..24], &1u16.to_le_bytes());
        assert_eq!(&prepared[24..28], &12_000u32.to_le_bytes());
        assert_eq!(&prepared[40..44], &21_600_000u32.to_le_bytes());
        assert!(prepared[44..].iter().all(|&sample| sample == 0));
        let mut segments = wav_segments(&prepared, 180).unwrap();
        for _ in 0..5 {
            let segment = segments.next().unwrap().unwrap();
            assert_eq!(segment.len(), 4_320_044);
            assert_eq!(&segment[40..44], &4_320_000u32.to_le_bytes());
        }
        assert!(segments.next().is_none());
        assert_eq!(fs::metadata(&path).unwrap().len(), 172_800_044);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn preserves_small_wav_bytes() {
        let directory =
            std::env::temp_dir().join(format!("speakex-openai-small-audio-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let directory = directory.canonicalize().unwrap();
        let path = directory.join("recording-small.wav");
        let mut bytes = Vec::new();
        write_wav_header(&mut bytes, 44_100, 2, 8).unwrap();
        bytes.write_all(&[11; 8]).unwrap();
        fs::write(&path, &bytes).unwrap();

        assert_eq!(prepare(&path).unwrap(), bytes);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn downmixes_and_resamples_fractional_rate_without_dropping_the_tail() {
        let mut audio = Vec::new();
        write_wav_header(&mut audio, 14_000, 2, 12).unwrap();
        for sample in [120, 120, 240, 480, 600, 600i16] {
            audio.extend_from_slice(&sample.to_le_bytes());
        }

        let prepared = prepare_mono_wav(audio.as_slice(), audio.len() as u64).unwrap();
        let (samples, remainder) = prepared[44..].as_chunks::<2>();
        assert!(remainder.is_empty());
        let samples: Vec<i16> = samples.iter().copied().map(i16::from_le_bytes).collect();
        assert_eq!(samples, [154, 428, 600]);
    }
}
