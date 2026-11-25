use crate::recording_files::WAV_HEADER_BYTES;
use std::io::{self, Read};

/// The app's validated recording format is a 44-byte header followed by 16-bit PCM.
pub(crate) struct PcmWav<R> {
    recording: R,
    channels: u16,
    sample_rate: u32,
    frame_count: u64,
}

impl<R: Read> PcmWav<R> {
    pub(crate) fn read(mut recording: R, size: u64) -> io::Result<Self> {
        let mut header = [0; WAV_HEADER_BYTES as usize];
        recording.read_exact(&mut header)?;
        let channels = u16::from_le_bytes([header[22], header[23]]);
        let sample_rate = u32::from_le_bytes(header[24..28].try_into().unwrap());
        let frame_bytes = u64::from(channels) * 2;
        let data_size = size
            .checked_sub(WAV_HEADER_BYTES)
            .filter(|&bytes| bytes > 0 && frame_bytes > 0 && bytes.is_multiple_of(frame_bytes))
            .ok_or(io::ErrorKind::InvalidData)?;
        if sample_rate == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }

        Ok(Self {
            recording,
            channels,
            sample_rate,
            frame_count: data_size / frame_bytes,
        })
    }

    pub(crate) fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub(crate) fn mono_sample_count(&self, output_rate: u32) -> u64 {
        (self.frame_count * u64::from(output_rate)).div_ceil(u64::from(self.sample_rate))
    }

    pub(crate) fn resample_mono(
        mut self,
        output_rate: u32,
        mut write_sample: impl FnMut(i16),
    ) -> io::Result<()> {
        let frame_bytes = usize::from(self.channels) * 2;
        let mut frames = vec![0; (64 * 1024 / frame_bytes).max(1) * frame_bytes];
        let mut remaining = self.frame_count;
        let mut weight_used = 0;
        let mut sum = 0i64;
        while remaining > 0 {
            let batch_size = remaining.min((frames.len() / frame_bytes) as u64) as usize;
            let batch = &mut frames[..batch_size * frame_bytes];
            self.recording.read_exact(batch)?;
            for frame in batch.chunks_exact(frame_bytes) {
                let (samples, _) = frame.as_chunks::<2>();
                let mono = samples
                    .iter()
                    .map(|&sample| i64::from(i16::from_le_bytes(sample)))
                    .sum::<i64>()
                    / i64::from(self.channels);

                // Average over each output interval, including fractional input frames.
                let mut weight_left = output_rate;
                while weight_left > 0 {
                    let weight = weight_left.min(self.sample_rate - weight_used);
                    sum += mono * i64::from(weight);
                    weight_used += weight;
                    weight_left -= weight;
                    if weight_used == self.sample_rate {
                        write_sample((sum / i64::from(self.sample_rate)) as i16);
                        weight_used = 0;
                        sum = 0;
                    }
                }
            }
            remaining -= batch_size as u64;
        }
        if weight_used > 0 {
            write_sample((sum / i64::from(weight_used)) as i16);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording_files::write_wav_header;

    #[test]
    fn converts_low_rate_stereo_pcm_to_whisper_rate_without_losing_samples() {
        let mut bytes = Vec::new();
        write_wav_header(&mut bytes, 8_000, 2, 12).unwrap();
        for sample in [1_200, 800, 2_000, 2_000, -3_000, -3_000i16] {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }

        let wav = PcmWav::read(bytes.as_slice(), bytes.len() as u64).unwrap();
        assert_eq!(wav.mono_sample_count(16_000), 6);
        let mut output = Vec::new();
        wav.resample_mono(16_000, |sample| output.push(sample))
            .unwrap();
        assert_eq!(output, [1_000, 1_000, 2_000, 2_000, -3_000, -3_000]);
    }
    #[test]
    fn downsamples_fractional_rate_stereo_at_whisper_rate() {
        let mut bytes = Vec::new();
        write_wav_header(&mut bytes, 44_100, 2, 441 * 4).unwrap();
        for _ in 0..441 {
            bytes.extend_from_slice(&12_000i16.to_le_bytes());
            bytes.extend_from_slice(&(-8_000i16).to_le_bytes());
        }

        let wav = PcmWav::read(bytes.as_slice(), bytes.len() as u64).unwrap();
        assert_eq!(wav.mono_sample_count(16_000), 160);
        let mut output = Vec::new();
        wav.resample_mono(16_000, |sample| output.push(sample))
            .unwrap();
        assert_eq!(output, [2_000; 160]);
    }
}
