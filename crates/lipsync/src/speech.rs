use std::io::Cursor;

use rubato::audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::{Error, Result};

pub const SAMPLE_RATE: u32 = 16_000;

const RESAMPLING_CHUNK_FRAMES: usize = 1024;

/// One voice, mono, at the rate speech is analysed at.
#[derive(Clone, Debug, PartialEq)]
pub struct Speech {
    samples: Vec<f32>,
}

impl Speech {
    pub fn decode(encoded: Vec<u8>) -> Result<Self> {
        let stream = MediaSourceStream::new(Box::new(Cursor::new(encoded)), Default::default());
        let mut format = symphonia::default::get_probe().probe(
            &Hint::new(),
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(Error::NoAudio)?;
        let track_id = track.id;
        let codec = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or(Error::NoAudio)?;
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())?;

        let mut mono = Vec::new();
        let mut interleaved = Vec::new();
        let mut sample_rate = 0;
        while let Some(packet) = format.next_packet()? {
            if packet.track_id != track_id {
                continue;
            }
            let decoded = match decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_)) => continue,
                Err(error) => return Err(error.into()),
            };
            sample_rate = decoded.spec().rate();
            let channel_count = decoded.spec().channels().count();
            decoded.copy_to_vec_interleaved(&mut interleaved);
            mono.extend(
                interleaved
                    .chunks_exact(channel_count)
                    .map(|frame| frame.iter().sum::<f32>() / channel_count as f32),
            );
        }
        Self::from_mono(mono, sample_rate)
    }

    pub fn from_mono(samples: Vec<f32>, sample_rate: u32) -> Result<Self> {
        if samples.is_empty() {
            return Err(Error::NoAudio);
        }
        if sample_rate == SAMPLE_RATE {
            return Ok(Self { samples });
        }

        let frame_count = samples.len();
        let unsupported = || Error::UnsupportedSampleRate(sample_rate);
        let mut resampler = Fft::<f32>::new(
            sample_rate as usize,
            SAMPLE_RATE as usize,
            RESAMPLING_CHUNK_FRAMES,
            1,
            FixedSync::Both,
        )
        .map_err(|_| unsupported())?;
        let input =
            InterleavedOwned::new_from(samples, 1, frame_count).map_err(|_| unsupported())?;
        let resampled = resampler
            .process_all(&input, frame_count, None)
            .map_err(|_| unsupported())?;
        Ok(Self {
            samples: resampled.take_data(),
        })
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / SAMPLE_RATE as f32
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    fn tone(frequency: f32, sample_rate: u32, seconds: f32) -> Vec<f32> {
        (0..(sample_rate as f32 * seconds) as usize)
            .map(|index| (TAU * frequency * index as f32 / sample_rate as f32).sin())
            .collect()
    }

    fn loudness(samples: &[f32]) -> f32 {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn audio_already_at_the_analysis_rate_is_kept_as_it_is() {
        let samples = tone(440.0, SAMPLE_RATE, 0.5);
        assert_eq!(
            Speech::from_mono(samples.clone(), SAMPLE_RATE)
                .unwrap()
                .samples(),
            samples
        );
    }

    #[test]
    fn resampling_keeps_length_and_loudness() {
        let speech = Speech::from_mono(tone(440.0, 48_000, 1.0), 48_000).unwrap();

        assert!((speech.duration() - 1.0).abs() < 0.01);
        assert!(
            (loudness(speech.samples()) - loudness(&tone(440.0, SAMPLE_RATE, 1.0))).abs() < 0.02
        );
    }

    #[test]
    fn pitches_too_high_for_the_analysis_rate_are_removed() {
        let speech = Speech::from_mono(tone(12_000.0, 48_000, 1.0), 48_000).unwrap();
        assert!(loudness(speech.samples()) < 0.02);
    }

    #[test]
    fn silence_free_input_is_required() {
        assert!(matches!(
            Speech::from_mono(Vec::new(), 48_000),
            Err(Error::NoAudio)
        ));
    }
}
