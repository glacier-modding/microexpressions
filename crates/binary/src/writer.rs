/// Appends little-endian values to a growing block of data.
#[derive(Default)]
pub struct Writer {
    data: Vec<u8>,
}

impl Writer {
    pub fn put(&mut self, bytes: &[u8]) {
        self.data.extend_from_slice(bytes);
    }

    pub fn u8(&mut self, value: u8) {
        self.put(&value.to_le_bytes());
    }

    pub fn u16(&mut self, value: u16) {
        self.put(&value.to_le_bytes());
    }

    pub fn i16(&mut self, value: i16) {
        self.put(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.put(&value.to_le_bytes());
    }

    pub fn i32(&mut self, value: i32) {
        self.put(&value.to_le_bytes());
    }

    pub fn f32(&mut self, value: f32) {
        self.put(&value.to_le_bytes());
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reader;

    #[test]
    fn written_values_read_back() {
        let mut writer = Writer::default();
        writer.u8(7);
        writer.i16(-2);
        writer.u32(0xDEAD_BEEF);
        writer.f32(0.25);
        let bytes = writer.into_bytes();
        let mut reader = Reader::new(&bytes);

        assert_eq!(bytes.len(), 11);
        assert_eq!(reader.u8(), Ok(7));
        assert_eq!(reader.i16(), Ok(-2));
        assert_eq!(reader.u32(), Ok(0xDEAD_BEEF));
        assert_eq!(reader.f32(), Ok(0.25));
    }
}
