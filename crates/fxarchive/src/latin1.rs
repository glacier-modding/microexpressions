use crate::error::{Error, Result};

pub(crate) fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

pub(crate) fn encode(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|character| {
            u8::try_from(character).map_err(|_| Error::UnencodableCharacter(character))
        })
        .collect()
}
