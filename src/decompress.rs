use crate::error::{ParseError, Result};
use flate2::read::ZlibDecoder;
use std::io::Read;

/// Unpack a replay file: `l33t`, u32 size, then a zlib stream.
pub fn decompress(file_data: &[u8]) -> Result<Vec<u8>> {
    if file_data.len() < 8 {
        return Err(ParseError::InvalidMagic(
            file_data[..file_data.len().min(4)].to_vec(),
        ));
    }
    if &file_data[..4] != b"l33t" {
        return Err(ParseError::InvalidMagic(file_data[..4].to_vec()));
    }
    // Skip 4 bytes magic + 4 bytes decompressed size
    let compressed = &file_data[8..];

    // Try standard zlib first
    let mut decoder = ZlibDecoder::new(compressed);
    let mut decompressed = Vec::new();
    match decoder.read_to_end(&mut decompressed) {
        Ok(_) => Ok(decompressed),
        Err(_) => {
            // Try raw deflate (wbits=-15)
            use flate2::read::DeflateDecoder;
            let mut decoder = DeflateDecoder::new(compressed);
            let mut decompressed = Vec::new();
            decoder
                .read_to_end(&mut decompressed)
                .map_err(|e| ParseError::DecompressFailed(e.to_string()))?;
            Ok(decompressed)
        }
    }
}
