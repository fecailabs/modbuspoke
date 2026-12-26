use std::fmt;

const DIGITS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexError {
    Empty,
    OddLength,
    BadDigit(char),
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HexError::Empty => write!(f, "empty hex input"),
            HexError::OddLength => write!(f, "odd number of hex digits"),
            HexError::BadDigit(c) => write!(f, "invalid hex digit {c:?}"),
        }
    }
}

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize]);
        out.push(DIGITS[(byte & 0x0f) as usize]);
    }
    out
}

pub fn decode(text: &str) -> Result<Vec<u8>, HexError> {
    let mut nibbles = Vec::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_whitespace() || c == ':' || c == ',' {
            continue;
        }
        let value = c.to_digit(16).ok_or(HexError::BadDigit(c))?;
        nibbles.push(value as u8);
    }
    if nibbles.is_empty() {
        return Err(HexError::Empty);
    }
    if nibbles.len() % 2 != 0 {
        return Err(HexError::OddLength);
    }
    Ok(nibbles
        .chunks(2)
        .map(|pair| (pair[0] << 4) | pair[1])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASK_FRAME: &str = "000100000006010300000001";

    #[test]
    fn encodes_task_vector_lowercase() {
        let frame = [
            0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01,
        ];
        assert_eq!(encode(&frame), TASK_FRAME);
    }

    #[test]
    fn decodes_task_vector_exact() {
        let expected = vec![
            0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01,
        ];
        assert_eq!(decode(TASK_FRAME).expect("decode"), expected);
    }

    #[test]
    fn roundtrips_all_byte_values() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        assert_eq!(decode(&encode(&bytes)).expect("decode"), bytes);
    }

    #[test]
    fn tolerates_separators_and_case() {
        assert_eq!(
            decode("00 01:AB, cd").expect("decode"),
            vec![0x00, 0x01, 0xab, 0xcd]
        );
    }

    #[test]
    fn rejects_bad_digit() {
        assert_eq!(decode("00zz01"), Err(HexError::BadDigit('z')));
        assert_eq!(decode("0x01"), Err(HexError::BadDigit('x')));
    }

    #[test]
    fn rejects_odd_length_and_empty() {
        assert_eq!(decode("abc"), Err(HexError::OddLength));
        assert_eq!(decode(""), Err(HexError::Empty));
        assert_eq!(decode("  "), Err(HexError::Empty));
    }
}
