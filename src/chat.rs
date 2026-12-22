use crate::binary::Reader;
use crate::types::ChatMessage;

pub fn parse_initial_chat(data: &[u8]) -> (usize, Vec<ChatMessage>) {
    let mut messages = Vec::new();
    let idx = match crate::command::find_stream_start(data) {
        Some(i) => i,
        None => return (0, messages),
    };

    let position = idx + 142;
    if position + 4 > data.len() {
        return (idx, messages);
    }

    let message_end = crate::command::has_message_end(data);
    let mut r = Reader::from_offset(data, position);
    let count = match r.read_u32() {
        Ok(c) if c <= 500 => c,
        _ => return (idx, messages),
    };

    for _ in 0..count {
        let result: std::result::Result<(), ()> = (|| {
            let from_id = r.read_u32().map_err(|_| ())?;
            let to_id = r.read_u32().map_err(|_| ())?;
            let buf_len = r.read_u32().map_err(|_| ())? as usize;
            if buf_len > 1000 {
                return Err(());
            }
            if r.pos() + buf_len * 2 > r.data().len() {
                return Err(());
            }
            let msg_data = &r.data()[r.pos()..r.pos() + buf_len * 2];
            let chars: Vec<u16> = msg_data
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let msg = String::from_utf16(&chars).unwrap_or_default();
            r.skip(buf_len * 2).map_err(|_| ())?;
            if message_end {
                r.skip(1).map_err(|_| ())?;
            }
            messages.push(ChatMessage {
                from_id,
                to_id,
                message: msg,
                time: 0,
            });
            Ok(())
        })();
        if result.is_err() {
            break;
        }
    }

    (r.pos(), messages)
}
