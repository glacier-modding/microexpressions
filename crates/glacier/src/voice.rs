use std::io::Cursor;

use ww2ogg::{CodebookLibrary, WwiseRiffVorbis};

use crate::{Error, Result};

const WWISE_VORBIS_FORMAT: [u8; 2] = [0xFF, 0xFF];

/// Whether audio is in the form the game keeps its voice lines in.
pub fn is_voice(audio: &[u8]) -> bool {
    audio.starts_with(b"RIFF")
        && audio.get(8..16) == Some(b"WAVEfmt ")
        && audio.get(20..22) == Some(&WWISE_VORBIS_FORMAT)
}

/// Voice lines are Wwise Vorbis, which leaves out the setup data an ordinary decoder expects.
pub fn ogg_vorbis_from_voice(voice: &[u8]) -> Result<Vec<u8>> {
    let unusable = |error: ww2ogg::WemError| Error::Malformed(format!("voice audio: {error}"));
    let codebooks = CodebookLibrary::aotuv_codebooks().map_err(unusable)?;
    let mut ogg_vorbis = Vec::new();
    WwiseRiffVorbis::new(Cursor::new(voice), codebooks)
        .map_err(unusable)?
        .generate_ogg(&mut ogg_vorbis)
        .map_err(unusable)?;
    Ok(ogg_vorbis)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff_wave_with_format(format: [u8; 2]) -> Vec<u8> {
        let mut audio = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        audio.extend(format);
        audio.extend([0; 14]);
        audio
    }

    #[test]
    fn only_wwise_vorbis_is_taken_for_a_voice_line() {
        assert!(is_voice(&riff_wave_with_format(WWISE_VORBIS_FORMAT)));
        assert!(!is_voice(&riff_wave_with_format([1, 0])));
        assert!(!is_voice(b"OggS"));
        assert!(!is_voice(b""));
    }
}
