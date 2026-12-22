use crate::binary::{search, Reader};
use crate::types::Team;

pub fn parse_teams(data: &[u8]) -> Vec<Team> {
    let mut teams = Vec::new();
    let mut position = 0usize;

    loop {
        match search(data, b"\x54\x45", position) {
            None => break,
            Some(idx) => {
                position = idx + 6;
                if position + 4 > data.len() {
                    break;
                }
                let mut r = Reader::from_offset(data, position);
                if let Ok(key) = r.read_u32() {
                    position = r.pos();
                    if key == 12 {
                        let result: std::result::Result<(), ()> = (|| {
                            let team_id = r.read_u32().map_err(|_| ())?;
                            let str_len = r.read_u32().map_err(|_| ())? as usize;
                            if str_len > 200 {
                                return Err(());
                            }
                            if r.pos() + str_len * 2 > data.len() {
                                return Err(());
                            }
                            let team_name =
                                decode_utf16le(&data[r.pos()..r.pos() + str_len * 2])
                                    .unwrap_or_default();
                            r.skip(str_len * 2).map_err(|_| ())?;
                            let member_count = r.read_u32().map_err(|_| ())? as usize;
                            // "TE" also occurs by chance, with any number after it.
                            if member_count > 16 {
                                return Err(());
                            }
                            let mut members = Vec::with_capacity(member_count);
                            for _ in 0..member_count {
                                members.push(r.read_u32().map_err(|_| ())?);
                            }
                            teams.push(Team {
                                id: team_id,
                                name: team_name,
                                members,
                            });
                            position = r.pos();
                            Ok(())
                        })();
                        if result.is_err() {
                            continue;
                        }
                    }
                }
            }
        }
    }
    teams
}

fn decode_utf16le(data: &[u8]) -> Option<String> {
    let chars: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&chars).ok()
}

#[cfg(test)]
mod tests {
    use super::parse_teams;

    #[test]
    fn a_chance_match_asks_for_no_memory() {
        // Tag, 4 bytes, key 12, team 1, a name of 0 letters, then the number of members.
        let team = |members: u32| [b"TE\0\0\0\0".as_slice(), &12u32.to_le_bytes(), &1u32.to_le_bytes(), &[0; 4], &members.to_le_bytes(), &7u32.to_le_bytes()].concat();
        assert!(parse_teams(&team(u32::MAX)).is_empty());
        assert_eq!(parse_teams(&team(1))[0].members, [7]);
    }
}
