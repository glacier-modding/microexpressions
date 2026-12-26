use serde::Serialize;

use crate::archive::{ArchiveReader, ArchiveWriter, class};
use crate::error::{Error, Result};
use crate::evaluation::key_on_curve;
use binary::{Reader, Writer};

const KEY_STREAM_TERMINATOR: u8 = 0xFF;
const HAS_VALUE: u8 = 0b0000_0001;
const SLOPE_OUT_MIRRORS_SLOPE_IN: u8 = 0b0000_0010;
const SLOPE_IN_WIDTH_SHIFT: u32 = 2;
const SLOPE_OUT_WIDTH_SHIFT: u32 = 4;
const SLOPE_WIDTH_MASK: u8 = 0b11;
const UNUSED_CONTROL_BITS: u8 = 0b1100_0000;

const QUANTIZED_SINE_SPAN: f32 = 1.999_998;
const QUANTIZED_SINE_BIAS: f32 = 0.999_999;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AnimKey {
    pub time: f32,
    pub value: f32,
    pub slope_in: f32,
    pub slope_out: f32,
}

impl AnimKey {
    pub fn flat(time: f32, value: f32) -> Self {
        Self {
            time,
            value,
            slope_in: 0.0,
            slope_out: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AnimCurve {
    pub name: String,
    pub keys: Vec<AnimKey>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CompressedAnimCurve {
    pub name: String,
    pub min_value: f32,
    pub max_value: f32,
    pub start_frame: i32,
    pub keys: Vec<CompressedKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CompressedKey {
    pub frames_since_previous_key: u8,
    pub quantized_value: Option<u8>,
    pub slope_in: CompressedSlope,
    pub slope_out: CompressedSlope,
    pub slope_out_mirrors_slope_in: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum CompressedSlope {
    Flat,
    Byte(u8),
    Word(u16),
    Exact(f32),
}

impl AnimKey {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        Ok(Self {
            time: reader.read_f32()?,
            value: reader.read_f32()?,
            slope_in: reader.read_f32()?,
            slope_out: reader.read_f32()?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) {
        writer.write_f32(self.time);
        writer.write_f32(self.value);
        writer.write_f32(self.slope_in);
        writer.write_f32(self.slope_out);
    }
}

impl AnimCurve {
    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::ANIM_CURVE)?;
        Ok(Self {
            name: reader.read_named_object_name()?,
            keys: reader.read_array(AnimKey::read)?,
        })
    }

    pub(crate) fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::ANIM_CURVE);
        writer.write_named_object_name(&self.name);
        writer.write_array(&self.keys, |writer, key| {
            key.write(writer);
            Ok(())
        })
    }
}

impl CompressedAnimCurve {
    /// Keys snap to whole frames and values to 256 steps between the lowest and highest key.
    pub fn encode(name: impl Into<String>, keys: &[AnimKey], frame_rate: f32) -> Result<Self> {
        let name = name.into();
        let frame_of = |key: &AnimKey| (key.time * frame_rate).round() as i32;
        let keys = &with_long_waits_bridged(keys, frame_rate);
        let values = || keys.iter().map(|key| key.value);
        let min_value = values().reduce(f32::min).unwrap_or(0.0);
        let max_value = values().reduce(f32::max).unwrap_or(0.0);
        let value_span = max_value - min_value;
        let start_frame = keys.first().map_or(0, frame_of);

        let mut previous_frame = None;
        let mut compressed_keys = Vec::with_capacity(keys.len());
        for key in keys {
            let frame = frame_of(key);
            let frames_since_previous_key = match previous_frame {
                None => Some(0),
                Some(previous) if frame > previous => u8::try_from(frame - previous).ok(),
                Some(_) => None,
            }
            .ok_or_else(|| {
                Error::Unwritable(format!(
                    "curve {name} needs every key on a later frame than the one before it"
                ))
            })?;
            previous_frame = Some(frame);

            let quantized_value = match key.value {
                0.0 => None,
                _ if value_span == 0.0 => Some(0),
                value => Some(((value - min_value) / value_span * 255.0).round() as u8),
            };
            let slope_out_mirrors_slope_in = key.slope_out == key.slope_in;
            compressed_keys.push(CompressedKey {
                frames_since_previous_key,
                quantized_value,
                slope_in: CompressedSlope::exactly(key.slope_in),
                slope_out: if slope_out_mirrors_slope_in {
                    CompressedSlope::Flat
                } else {
                    CompressedSlope::exactly(key.slope_out)
                },
                slope_out_mirrors_slope_in,
            });
        }
        Ok(Self {
            name,
            min_value,
            max_value,
            start_frame,
            keys: compressed_keys,
        })
    }

    pub fn decoded_keys(&self, frame_rate: f32) -> Vec<AnimKey> {
        let value_span = self.max_value - self.min_value;
        let mut frame = self.start_frame;
        self.keys
            .iter()
            .map(|key| {
                frame += i32::from(key.frames_since_previous_key);
                let slope_in = key.slope_in.decoded();
                AnimKey {
                    time: frame as f32 / frame_rate,
                    value: key.quantized_value.map_or(0.0, |quantized| {
                        self.min_value + f32::from(quantized) / 255.0 * value_span
                    }),
                    slope_in,
                    slope_out: if key.slope_out_mirrors_slope_in {
                        slope_in
                    } else {
                        key.slope_out.decoded()
                    },
                }
            })
            .collect()
    }

    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::COMPRESSED_ANIM_CURVE)?;
        let name = reader.read_named_object_name()?;
        let min_value = reader.read_f32()?;
        let max_value = reader.read_f32()?;
        let start_frame = reader.read_i32()?;
        let key_stream_length = reader.read_length()?;
        let key_stream_offset = reader.offset();
        let key_stream = reader.read_bytes(key_stream_length)?;
        let keys = decode_key_stream(key_stream).map_err(|reason| Error::Malformed {
            offset: key_stream_offset,
            reason: reason.to_owned(),
        })?;
        Ok(Self {
            name,
            min_value,
            max_value,
            start_frame,
            keys,
        })
    }

    pub(crate) fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::COMPRESSED_ANIM_CURVE);
        writer.write_named_object_name(&self.name);
        writer.write_f32(self.min_value);
        writer.write_f32(self.max_value);
        writer.write_i32(self.start_frame);
        let key_stream = encode_key_stream(&self.keys);
        writer.write_length(key_stream.len());
        writer.write_bytes(&key_stream);
        Ok(())
    }
}

/// A key can only say it comes up to 255 frames after the one before it.
fn with_long_waits_bridged(keys: &[AnimKey], frame_rate: f32) -> Vec<AnimKey> {
    let longest_wait = f32::from(u8::MAX) / frame_rate;
    let mut bridged: Vec<AnimKey> = Vec::with_capacity(keys.len());
    for key in keys {
        while let Some(previous) = bridged.last()
            && key.time - previous.time > longest_wait
        {
            bridged.push(key_on_curve(previous, key, previous.time + longest_wait));
        }
        bridged.push(*key);
    }
    bridged
}

impl CompressedSlope {
    fn exactly(slope: f32) -> Self {
        if slope == 0.0 {
            Self::Flat
        } else {
            Self::Exact(slope)
        }
    }

    pub fn decoded(self) -> f32 {
        match self {
            Self::Flat => 0.0,
            Self::Byte(quantized) => slope_from_quantized_sine(f32::from(quantized) / 255.0),
            Self::Word(quantized) => slope_from_quantized_sine(f32::from(quantized) / 65535.0),
            Self::Exact(slope) => slope,
        }
    }

    fn width_code(self) -> u8 {
        match self {
            Self::Flat => 0,
            Self::Byte(_) => 1,
            Self::Word(_) => 2,
            Self::Exact(_) => 3,
        }
    }

    fn read(width_code: u8, stream: &mut Reader) -> Result<Self> {
        Ok(match width_code {
            0 => Self::Flat,
            1 => Self::Byte(stream.u8()?),
            2 => Self::Word(stream.u16()?),
            _ => Self::Exact(stream.f32()?),
        })
    }

    fn write(self, stream: &mut Writer) {
        match self {
            Self::Flat => {}
            Self::Byte(quantized) => stream.u8(quantized),
            Self::Word(quantized) => stream.u16(quantized),
            Self::Exact(slope) => stream.f32(slope),
        }
    }
}

/// Slopes are stored as the sine of the tangent angle, which maps the whole real line onto a
/// fixed range that quantizes evenly.
fn slope_from_quantized_sine(fraction_of_range: f32) -> f32 {
    let sine = fraction_of_range * QUANTIZED_SINE_SPAN - QUANTIZED_SINE_BIAS;
    sine / (1.0 - sine * sine).sqrt()
}

impl CompressedKey {
    fn control_byte(&self) -> u8 {
        let mut control = 0;
        if self.quantized_value.is_some() {
            control |= HAS_VALUE;
        }
        if self.slope_out_mirrors_slope_in {
            control |= SLOPE_OUT_MIRRORS_SLOPE_IN;
        }
        control |= self.slope_in.width_code() << SLOPE_IN_WIDTH_SHIFT;
        control |= self.slope_out.width_code() << SLOPE_OUT_WIDTH_SHIFT;
        control
    }

    fn read(control: u8, stream: &mut Reader) -> Result<Self> {
        let frames_since_previous_key = stream.u8()?;
        let quantized_value = if control & HAS_VALUE != 0 {
            Some(stream.u8()?)
        } else {
            None
        };
        let slope_in =
            CompressedSlope::read((control >> SLOPE_IN_WIDTH_SHIFT) & SLOPE_WIDTH_MASK, stream)?;
        let slope_out = CompressedSlope::read(
            (control >> SLOPE_OUT_WIDTH_SHIFT) & SLOPE_WIDTH_MASK,
            stream,
        )?;
        Ok(Self {
            frames_since_previous_key,
            quantized_value,
            slope_in,
            slope_out,
            slope_out_mirrors_slope_in: control & SLOPE_OUT_MIRRORS_SLOPE_IN != 0,
        })
    }

    fn write(&self, stream: &mut Writer) {
        stream.u8(self.control_byte());
        stream.u8(self.frames_since_previous_key);
        if let Some(quantized_value) = self.quantized_value {
            stream.u8(quantized_value);
        }
        self.slope_in.write(stream);
        self.slope_out.write(stream);
    }
}

fn decode_key_stream(key_stream: &[u8]) -> std::result::Result<Vec<CompressedKey>, &'static str> {
    let mut stream = Reader::new(key_stream);
    let mut keys = Vec::new();
    loop {
        let control = stream
            .u8()
            .map_err(|_| "a compressed key stream has no terminator")?;
        if control == KEY_STREAM_TERMINATOR {
            break;
        }
        if control & UNUSED_CONTROL_BITS != 0 {
            return Err("a compressed key sets control bits with no known meaning");
        }
        keys.push(
            CompressedKey::read(control, &mut stream)
                .map_err(|_| "a compressed key is truncated")?,
        );
    }
    if stream.remaining() > 0 {
        return Err("a compressed key stream continues past its terminator");
    }
    Ok(keys)
}

fn encode_key_stream(keys: &[CompressedKey]) -> Vec<u8> {
    let mut stream = Writer::default();
    for key in keys {
        key.write(&mut stream);
    }
    stream.u8(KEY_STREAM_TERMINATOR);
    stream.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADAMS_APPLE_KEY_STREAM: [u8; 9] = [0x01, 0x00, 0x00, 0x03, 0x18, 0xFF, 0x00, 0x1A, 0xFF];

    fn adams_apple() -> CompressedAnimCurve {
        CompressedAnimCurve {
            name: "Adams_Apple".to_owned(),
            min_value: 0.0,
            max_value: 0.4,
            start_frame: -16,
            keys: decode_key_stream(&ADAMS_APPLE_KEY_STREAM).unwrap(),
        }
    }

    #[test]
    fn key_stream_from_a_game_archive_reencodes_identically() {
        let keys = decode_key_stream(&ADAMS_APPLE_KEY_STREAM).unwrap();
        assert_eq!(encode_key_stream(&keys), ADAMS_APPLE_KEY_STREAM);
    }

    #[test]
    fn decoded_keys_land_on_frames_and_span_the_value_range() {
        let keys = adams_apple().decoded_keys(60.0);
        let frames: Vec<f32> = keys.iter().map(|key| key.time * 60.0).collect();
        let values: Vec<f32> = keys.iter().map(|key| key.value).collect();

        assert_eq!(frames, [-16.0, 8.0, 34.0]);
        assert_eq!(values, [0.0, 0.4, 0.0]);
    }

    #[test]
    fn slopes_of_every_width_survive_a_round_trip() {
        let key = CompressedKey {
            frames_since_previous_key: 3,
            quantized_value: Some(0x92),
            slope_in: CompressedSlope::Word(0xFF52),
            slope_out: CompressedSlope::Byte(0xD8),
            slope_out_mirrors_slope_in: false,
        };
        let exact = CompressedKey {
            slope_in: CompressedSlope::Exact(-1.5),
            slope_out: CompressedSlope::Flat,
            ..key
        };

        let stream = encode_key_stream(&[key, exact]);
        assert_eq!(&stream[..6], [0x19, 0x03, 0x92, 0x52, 0xFF, 0xD8]);
        assert_eq!(decode_key_stream(&stream).unwrap(), [key, exact]);
    }

    #[test]
    fn a_mid_range_quantized_slope_is_nearly_flat() {
        assert!(CompressedSlope::Word(0x8000).decoded().abs() < 1e-4);
        assert!(CompressedSlope::Byte(0xFF).decoded() > 100.0);
    }

    #[test]
    fn encoded_keys_decode_to_nearly_the_same_curve() {
        let keys = [
            AnimKey::flat(-0.5, 0.0),
            AnimKey::flat(0.0, 0.8),
            AnimKey::flat(0.25, 0.3),
            AnimKey {
                slope_in: 1.5,
                slope_out: -2.0,
                ..AnimKey::flat(1.0, -0.2)
            },
        ];
        let decoded = CompressedAnimCurve::encode("open", &keys, 60.0)
            .unwrap()
            .decoded_keys(60.0);

        assert_eq!(decoded.len(), keys.len());
        for (decoded, original) in decoded.iter().zip(&keys) {
            assert_eq!(decoded.time, original.time);
            assert!(
                (decoded.value - original.value).abs() <= 1.0 / 255.0,
                "{decoded:?} vs {original:?}"
            );
            assert_eq!(
                (decoded.slope_in, decoded.slope_out),
                (original.slope_in, original.slope_out)
            );
        }
        assert_eq!(decoded[0].value, 0.0);
    }

    #[test]
    fn keys_too_far_apart_to_store_gain_keys_that_keep_the_curve() {
        let rise_over_ten_seconds = AnimCurve {
            name: "Head Pitch".to_owned(),
            keys: vec![AnimKey::flat(0.0, 0.0), AnimKey::flat(10.0, 2.0)],
        };
        let stored = AnimCurve {
            name: rise_over_ten_seconds.name.clone(),
            keys: CompressedAnimCurve::encode("Head Pitch", &rise_over_ten_seconds.keys, 60.0)
                .unwrap()
                .decoded_keys(60.0),
        };

        assert_eq!(stored.keys.len(), 4);
        for tenth in 0..=100 {
            let time = tenth as f32 / 10.0;
            let difference = stored.value_at(time) - rise_over_ten_seconds.value_at(time);
            assert!(difference.abs() < 0.01, "{difference} at {time}s");
        }
    }

    #[test]
    fn encoded_flat_keys_use_the_most_common_shipped_layout() {
        let curve = CompressedAnimCurve::encode(
            "Blink",
            &[AnimKey::flat(0.0, 0.0), AnimKey::flat(0.1, 1.0)],
            60.0,
        )
        .unwrap();

        assert_eq!(
            (curve.min_value, curve.max_value, curve.start_frame),
            (0.0, 1.0, 0)
        );
        assert_eq!(
            encode_key_stream(&curve.keys),
            [0x02, 0x00, 0x03, 0x06, 0xFF, 0xFF]
        );
    }

    #[test]
    fn a_constant_curve_keeps_its_value() {
        let decoded = CompressedAnimCurve::encode(
            "Dialogue",
            &[AnimKey::flat(0.0, 1.0), AnimKey::flat(2.0, 1.0)],
            60.0,
        )
        .unwrap()
        .decoded_keys(60.0);
        assert_eq!(
            decoded.iter().map(|key| key.value).collect::<Vec<_>>(),
            [1.0, 1.0]
        );
    }

    #[test]
    fn keys_out_of_order_or_sharing_a_frame_cannot_be_encoded() {
        assert!(
            CompressedAnimCurve::encode(
                "open",
                &[AnimKey::flat(1.0, 0.0), AnimKey::flat(0.5, 1.0)],
                60.0
            )
            .is_err()
        );
        assert!(
            CompressedAnimCurve::encode(
                "open",
                &[AnimKey::flat(1.0, 0.0), AnimKey::flat(1.001, 1.0)],
                60.0
            )
            .is_err()
        );
    }

    #[test]
    fn streams_without_a_terminator_are_rejected() {
        assert!(decode_key_stream(&[0x01, 0x00, 0x00]).is_err());
        assert!(decode_key_stream(&[0xFF, 0x00]).is_err());
    }
}
