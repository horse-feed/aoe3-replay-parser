use crate::error::{ParseError, Result};

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn from_offset(data: &'a [u8], offset: usize) -> Self {
        Self { data, pos: offset }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn read_byte(&mut self) -> Result<u8> {
        if self.pos >= self.data.len() {
            return Err(ParseError::Parse("read_byte: out of bounds".into()));
        }
        let val = self.data[self.pos];
        self.pos += 1;
        Ok(val)
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        if self.pos + 4 > self.data.len() {
            return Err(ParseError::Parse("read_u32: out of bounds".into()));
        }
        let val = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(val)
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        if self.pos + 4 > self.data.len() {
            return Err(ParseError::Parse("read_i32: out of bounds".into()));
        }
        let val = i32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(val)
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        if self.pos + 4 > self.data.len() {
            return Err(ParseError::Parse("read_f32: out of bounds".into()));
        }
        let val = f32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(val)
    }

    /// Read a UTF-16LE string: uint32 length (in chars), then length*2 bytes.
    pub fn read_string(&mut self) -> Result<Option<String>> {
        let length = self.read_u32()? as usize;
        if length == 0 || length > 10000 {
            return Ok(None);
        }
        let byte_len = length * 2;
        if self.pos + byte_len > self.data.len() {
            return Err(ParseError::Parse("read_string: out of bounds".into()));
        }
        let slice = &self.data[self.pos..self.pos + byte_len];
        self.pos += byte_len;
        let chars: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        match String::from_utf16(&chars) {
            Ok(s) => Ok(Some(s)),
            Err(_) => {
                // fallback: try UTF-8
                match std::str::from_utf8(slice) {
                    Ok(s) => Ok(Some(s.to_string())),
                    Err(_) => Ok(None),
                }
            }
        }
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        if n > self.remaining() {
            return Err(ParseError::Parse(format!(
                "skip({}): out of bounds at pos {}",
                n, self.pos
            )));
        }
        self.pos += n;
        Ok(())
    }

    pub fn peek_byte(&self) -> Option<u8> {
        if self.pos < self.data.len() {
            Some(self.data[self.pos])
        } else {
            None
        }
    }

    pub fn read_u32_at(&self, offset: usize) -> Result<u32> {
        if offset + 4 > self.data.len() {
            return Err(ParseError::Parse("read_u32_at: out of bounds".into()));
        }
        Ok(u32::from_le_bytes(
            self.data[offset..offset + 4].try_into().unwrap(),
        ))
    }

    pub fn read_f32_at(&self, offset: usize) -> Result<f32> {
        if offset + 4 > self.data.len() {
            return Err(ParseError::Parse("read_f32_at: out of bounds".into()));
        }
        Ok(f32::from_le_bytes(
            self.data[offset..offset + 4].try_into().unwrap(),
        ))
    }
}

/// Search for a byte pattern in data starting from `start`. Returns the index or None.
pub fn search(data: &[u8], pattern: &[u8], start: usize) -> Option<usize> {
    if pattern.is_empty() || start + pattern.len() > data.len() {
        return None;
    }
    memchr::memmem::find(&data[start..], pattern).map(|i| i + start)
}
