use serde::Serialize;

/// A JSON description followed by the bulk numbers it refers to, so large arrays reach the
/// interface without being spelled out as text.
pub struct Packet {
    description: Vec<u8>,
    numbers: Vec<u8>,
}

/// Where a run of numbers sits in a packet
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Span {
    pub offset: usize,
    pub count: usize,
}

#[derive(Default)]
pub struct Numbers {
    bytes: Vec<u8>,
}

const ALIGNMENT: usize = 4;

impl Numbers {
    pub fn floats(&mut self, values: impl IntoIterator<Item = f32>) -> Span {
        self.append(values.into_iter().map(f32::to_le_bytes))
    }

    pub fn unsigned_shorts(&mut self, values: impl IntoIterator<Item = u16>) -> Span {
        self.append(values.into_iter().map(u16::to_le_bytes))
    }

    pub fn bytes(&mut self, values: impl IntoIterator<Item = u8>) -> Span {
        self.append(values.into_iter().map(|value| [value]))
    }

    fn append<const N: usize>(&mut self, values: impl Iterator<Item = [u8; N]>) -> Span {
        let offset = self.bytes.len();
        let mut count = 0;
        for value in values {
            self.bytes.extend_from_slice(&value);
            count += 1;
        }
        self.bytes
            .resize(self.bytes.len().next_multiple_of(ALIGNMENT), 0);
        Span { offset, count }
    }
}

impl Packet {
    pub fn new(description: &impl Serialize, numbers: Numbers) -> Self {
        Self {
            description: serde_json::to_vec(description)
                .expect("packet descriptions hold only plain data"),
            numbers: numbers.bytes,
        }
    }

    pub fn describing(description: &impl Serialize) -> Self {
        Self::new(description, Numbers::default())
    }

    /// `u32` description length, the description padded to four bytes, then the numbers.
    pub fn to_bytes(&self) -> Vec<u8> {
        let padded_description_length = self.description.len().next_multiple_of(ALIGNMENT);
        let mut bytes =
            Vec::with_capacity(ALIGNMENT + padded_description_length + self.numbers.len());
        bytes.extend_from_slice(&(self.description.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.description);
        bytes.resize(ALIGNMENT + padded_description_length, b' ');
        bytes.extend_from_slice(&self.numbers);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_run_of_numbers_starts_on_a_four_byte_boundary() {
        let mut numbers = Numbers::default();
        let bones = numbers.bytes([1, 2, 3]);
        let corners = numbers.unsigned_shorts([7, 8, 9]);
        let weights = numbers.floats([0.5]);

        assert_eq!(
            bones,
            Span {
                offset: 0,
                count: 3
            }
        );
        assert_eq!(
            corners,
            Span {
                offset: 4,
                count: 3
            }
        );
        assert_eq!(
            weights,
            Span {
                offset: 12,
                count: 1
            }
        );
    }

    #[test]
    fn numbers_follow_the_padded_description() {
        let mut numbers = Numbers::default();
        numbers.floats([1.0]);
        let bytes = Packet::new(&"abc", numbers).to_bytes();

        assert_eq!(&bytes[..4], [5, 0, 0, 0]);
        assert_eq!(&bytes[4..12], b"\"abc\"   ");
        assert_eq!(&bytes[12..], 1.0f32.to_le_bytes());
    }
}
