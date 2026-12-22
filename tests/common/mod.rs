//! Reads replays with nothing but spec/replay_format.json, as a program that was
//! written from the spec would. Nothing here calls the parser.

use serde_json::{json, Map, Value};

pub fn spec() -> Value {
    serde_json::from_str(include_str!("../../spec/replay_format.json")).expect("the spec is valid JSON")
}

pub struct Reader<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let bytes = &self.data[self.pos..end.ok_or(format!("{n} bytes at {} run past the end", self.pos))?];
        self.pos += n;
        Ok(bytes)
    }
}

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn mask(v: &Value) -> u64 {
    u64::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
}

fn present(condition: &Value, known: &Map<String, Value>, r: &Reader, build: u64) -> bool {
    let conditions = condition.as_object().unwrap();
    let field = conditions.get("field").map_or(&Value::Null, |name| &known[name.as_str().unwrap()]);
    conditions.iter().all(|(key, want)| match key.as_str() {
        "field" => true,
        "in" => want.as_array().unwrap().contains(field),
        "mask" => field.as_u64().unwrap() & mask(want) != 0,
        "without" => field.as_u64().unwrap() & mask(want) == 0,
        "next_bytes" => r.data[r.pos..].starts_with(&unhex(want.as_str().unwrap())),
        "more_data" => (r.pos < r.data.len()) == want.as_bool().unwrap(),
        "build_min" => build >= want.as_u64().unwrap(),
        "build_max" => build <= want.as_u64().unwrap(),
        other => panic!("condition {other} is not in the conventions"),
    })
}

/// Read the fields of one record. `known` holds the fields a condition can refer to.
pub fn record(spec: &Value, layout: &Value, r: &mut Reader, build: u64, known: Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut out = known;
    for field in layout.as_array().unwrap() {
        if field.get("if").is_some_and(|c| !present(c, &out, r, build)) {
            continue;
        }
        let count = match field.get("count") {
            None => None,
            Some(Value::String(name)) => Some(out[name].as_u64().unwrap() as usize),
            Some(n) => Some(n.as_u64().unwrap() as usize),
        };
        let items = count.unwrap_or(1).saturating_mul(field.get("width").map_or(1, |w| w.as_u64().unwrap() as usize));
        if items > r.data.len() {
            return Err(format!("{} has {items} items", field["name"]));
        }
        let kind = field["type"].as_str().unwrap();
        let value = match kind {
            "bytes" => json!(hex(r.take(items)?)),
            "utf16" => {
                let units: Vec<u16> = r.take(items * 2)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                json!(String::from_utf16_lossy(&units))
            }
            _ => {
                let mut values = Vec::new();
                for _ in 0..items {
                    values.push(match kind {
                        "u8" => json!(r.take(1)?[0]),
                        "u16" => json!(u16::from_le_bytes(r.take(2)?.try_into().unwrap())),
                        "u32" => json!(u32::from_le_bytes(r.take(4)?.try_into().unwrap())),
                        "i32" => json!(i32::from_le_bytes(r.take(4)?.try_into().unwrap())),
                        "f32" => json!(f32::from_le_bytes(r.take(4)?.try_into().unwrap())),
                        "struct" if field["of"] == "command" => Value::Object(command(spec, r, build)?),
                        "struct" => {
                            let layout = &spec["command_stream"][field["of"].as_str().unwrap()];
                            Value::Object(record(spec, layout, r, build, Map::new())?)
                        }
                        other => panic!("type {other} is not in the conventions"),
                    });
                }
                if count.is_some() { Value::Array(values) } else { values.remove(0) }
            }
        };
        out.insert(field["name"].as_str().unwrap().into(), value);
    }
    Ok(out)
}

/// A command: the prefix, then the payload its id calls for.
pub fn command(spec: &Value, r: &mut Reader, build: u64) -> Result<Map<String, Value>, String> {
    let start = r.pos;
    let prefix = record(spec, &spec["command_prefix"], r, build, Map::new())?;
    let id = &prefix["command_id"];
    let known = spec["commands"].as_array().unwrap().iter().find(|c| &c["id"] == id);
    let layout = &known.ok_or(format!("command {id} is not in the spec"))?["payload"];
    let mut all = record(spec, layout, r, build, prefix)?;
    all.insert("at".into(), json!([start, r.pos]));
    Ok(all)
}
