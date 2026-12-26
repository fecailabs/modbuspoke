use std::fmt;

pub const HEADER_LEN: usize = 7;
pub const PROTOCOL_ID: u16 = 0;
pub const MAX_PDU_LEN: usize = 253;
pub const MAX_LENGTH: u16 = (MAX_PDU_LEN + 1) as u16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub transaction_id: u16,
    pub protocol_id: u16,
    pub length: u16,
    pub unit_id: u8,
}

impl Header {
    pub fn new(transaction_id: u16, unit_id: u8, pdu_len: usize) -> Header {
        Header {
            transaction_id,
            protocol_id: PROTOCOL_ID,
            length: pdu_len as u16 + 1,
            unit_id,
        }
    }

    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[..2].copy_from_slice(&self.transaction_id.to_be_bytes());
        out[2..4].copy_from_slice(&self.protocol_id.to_be_bytes());
        out[4..6].copy_from_slice(&self.length.to_be_bytes());
        out[6] = self.unit_id;
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Header, FrameError> {
        if bytes.len() < HEADER_LEN {
            return Err(FrameError::Short {
                got: bytes.len(),
                need: HEADER_LEN,
            });
        }
        let header = Header {
            transaction_id: u16::from_be_bytes([bytes[0], bytes[1]]),
            protocol_id: u16::from_be_bytes([bytes[2], bytes[3]]),
            length: u16::from_be_bytes([bytes[4], bytes[5]]),
            unit_id: bytes[6],
        };
        if header.protocol_id != PROTOCOL_ID {
            return Err(FrameError::ProtocolId(header.protocol_id));
        }
        if header.length < 2 || header.length > MAX_LENGTH {
            return Err(FrameError::Length(header.length));
        }
        Ok(header)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    Short { got: usize, need: usize },
    ProtocolId(u16),
    Length(u16),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Short { got, need } => {
                write!(f, "truncated mbap header: got {got} bytes, need {need}")
            }
            FrameError::ProtocolId(pid) => {
                write!(f, "mbap protocol id must be 0, got {pid}")
            }
            FrameError::Length(len) => {
                write!(f, "mbap length field {len} outside 2..={MAX_LENGTH}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    const TASK_FRAME: &str = "000100000006010300000001";

    #[test]
    fn encodes_exact_header_vector() {
        let header = Header::new(1, 1, 5);
        assert_eq!(header.encode(), [0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01]);
    }

    #[test]
    fn full_frame_matches_task_vector() {
        let header = Header::new(1, 1, 5);
        let pdu = [0x03, 0x00, 0x00, 0x00, 0x01];
        let mut frame = Vec::from(header.encode());
        frame.extend_from_slice(&pdu);
        assert_eq!(hex::encode(&frame), TASK_FRAME);
    }

    #[test]
    fn decodes_task_frame_exact() {
        let bytes = hex::decode(TASK_FRAME).expect("hex");
        let header = Header::decode(&bytes).expect("header");
        assert_eq!(
            header,
            Header {
                transaction_id: 1,
                protocol_id: 0,
                length: 6,
                unit_id: 1,
            }
        );
        assert_eq!(&bytes[HEADER_LEN..], &[0x03, 0x00, 0x00, 0x00, 0x01]);
    }

    #[test]
    fn roundtrips_arbitrary_header() {
        let header = Header {
            transaction_id: 0xBEEF,
            protocol_id: 0,
            length: 254,
            unit_id: 247,
        };
        assert_eq!(Header::decode(&header.encode()), Ok(header));
    }

    #[test]
    fn rejects_short_header() {
        assert_eq!(
            Header::decode(&[0u8; 6]),
            Err(FrameError::Short { got: 6, need: 7 })
        );
    }

    #[test]
    fn rejects_wrong_protocol_id() {
        let mut bytes = Header::new(1, 1, 5).encode();
        bytes[2] = 0x00;
        bytes[3] = 0x05;
        assert_eq!(Header::decode(&bytes), Err(FrameError::ProtocolId(5)));
    }

    #[test]
    fn rejects_out_of_range_length() {
        let mut bytes = Header::new(1, 1, 0).encode();
        bytes[4] = 0x00;
        bytes[5] = 0x01;
        assert_eq!(Header::decode(&bytes), Err(FrameError::Length(1)));
        bytes[4] = 0x00;
        bytes[5] = 0xFF;
        assert_eq!(Header::decode(&bytes), Err(FrameError::Length(255)));
    }

    #[test]
    fn frame_error_messages() {
        assert_eq!(
            FrameError::ProtocolId(5).to_string(),
            "mbap protocol id must be 0, got 5"
        );
        assert_eq!(
            FrameError::Length(1).to_string(),
            "mbap length field 1 outside 2..=254"
        );
    }
}
