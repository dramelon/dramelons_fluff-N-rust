//! `?query` strings: `a=1&b=two+words` -> `{a: "1", b: "two words"}`.

use std::collections::HashMap;

/// Most parameters read from one query string; the rest are ignored.
const MAX_PARAMS: usize = 32;

/// Decodes a query string (without the `?`). The first value of a repeated
/// name wins; `+` is a space; bad percent escapes are kept as written, and
/// invalid UTF-8 is replaced.
pub fn parse(query: Option<&str>) -> HashMap<String, String> {
    let mut params = HashMap::new();
    for pair in query
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .take(MAX_PARAMS)
    {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        params.entry(decode(name)).or_insert_with(|| decode(value));
    }
    params
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' => {
                let hex = bytes
                    .get(index + 1..index + 3)
                    .and_then(|hex| std::str::from_utf8(hex).ok())
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                if let Some(byte) = hex {
                    decoded.push(byte);
                    index += 2;
                } else {
                    decoded.push(b'%');
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_queries() {
        let params = parse(Some(
            "q=Dragon+Den&page=2&q=ignored&e=%F0%9F%8E%84&bad=%zz&flag",
        ));
        assert_eq!(params["q"], "Dragon Den");
        assert_eq!(params["page"], "2");
        assert_eq!(params["e"], "🎄");
        assert_eq!(params["bad"], "%zz");
        assert_eq!(params["flag"], "");
        assert!(parse(None).is_empty());
    }
}
