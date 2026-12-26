#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("data ends {missing} bytes short of what is stored at offset {offset}")]
pub struct OutOfBounds {
    pub offset: usize,
    pub missing: usize,
}

/// Reads little-endian values in sequence, starting anywhere in a block of data.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self::at(data, 0)
    }

    pub fn at(data: &'a [u8], offset: usize) -> Self {
        Self { data, offset }
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    pub fn take(&mut self, length: usize) -> Result<&'a [u8], OutOfBounds> {
        let end = self.offset.saturating_add(length);
        let taken = self.data.get(self.offset..end).ok_or_else(|| OutOfBounds {
            offset: self.offset,
            missing: end.saturating_sub(self.data.len()),
        })?;
        self.offset = end;
        Ok(taken)
    }

    pub fn skip(&mut self, length: usize) -> Result<(), OutOfBounds> {
        self.take(length).map(|_| ())
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], OutOfBounds> {
        Ok(self
            .take(N)?
            .try_into()
            .expect("take returns the requested length"))
    }

    pub fn u8(&mut self) -> Result<u8, OutOfBounds> {
        self.array().map(u8::from_le_bytes)
    }

    pub fn u16(&mut self) -> Result<u16, OutOfBounds> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn i16(&mut self) -> Result<i16, OutOfBounds> {
        self.array().map(i16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32, OutOfBounds> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Result<i32, OutOfBounds> {
        self.array().map(i32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Result<u64, OutOfBounds> {
        self.array().map(u64::from_le_bytes)
    }

    pub fn f32(&mut self) -> Result<f32, OutOfBounds> {
        self.array().map(f32::from_le_bytes)
    }

    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N], OutOfBounds> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = self.f32()?;
        }
        Ok(values)
    }

    /// Follows a stored offset to another place in the same data.
    pub fn reader_at_u32_offset(&mut self) -> Result<Self, OutOfBounds> {
        Ok(Self::at(self.data, self.u32()? as usize))
    }

    pub fn reader_at_u64_offset(&mut self) -> Result<Self, OutOfBounds> {
        Ok(Self::at(self.data, self.u64()? as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_in_sequence_as_little_endian() {
        let mut reader = Reader::new(&[0x01, 0x02, 0x03, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F]);

        assert_eq!(reader.u8(), Ok(0x01));
        assert_eq!(reader.u16(), Ok(0x0302));
        assert_eq!(reader.i16(), Ok(-1));
        assert_eq!(reader.f32(), Ok(1.0));
        assert_eq!((reader.offset(), reader.remaining()), (9, 0));
    }

    #[test]
    fn reading_past_the_end_reports_how_much_is_missing() {
        let mut reader = Reader::at(&[0; 6], 4);

        assert_eq!(
            reader.u32(),
            Err(OutOfBounds {
                offset: 4,
                missing: 2
            })
        );
        assert_eq!(reader.offset(), 4);
    }

    #[test]
    fn a_reader_placed_beyond_the_data_reads_nothing() {
        let mut reader = Reader::at(&[0; 4], 10);

        assert_eq!(reader.remaining(), 0);
        assert_eq!(
            reader.u8(),
            Err(OutOfBounds {
                offset: 10,
                missing: 7
            })
        );
    }

    #[test]
    fn stored_offsets_lead_to_other_parts_of_the_data() {
        let data = [8, 0, 0, 0, 0, 0, 0, 0, 0x2A, 0];
        let mut after_narrow_offset = Reader::new(&data).reader_at_u32_offset().unwrap();
        let mut after_wide_offset = Reader::new(&data).reader_at_u64_offset().unwrap();

        assert_eq!(after_narrow_offset.u16(), Ok(42));
        assert_eq!(after_wide_offset.u16(), Ok(42));
    }
}
