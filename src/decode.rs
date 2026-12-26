use crate::codes::FunctionCode;
use crate::exceptions::exception_label;
use crate::mbap::{FrameError, Header, HEADER_LEN};
use crate::pdu::unpack_bits;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PduView {
    ReadRequest {
        start: u16,
        count: u16,
    },
    BitReply {
        byte_count: u8,
        bits: Vec<bool>,
    },
    RegisterReply {
        byte_count: u8,
        values: Vec<u16>,
    },
    SingleWrite {
        address: u16,
        value: u16,
    },
    MultiWriteAck {
        address: u16,
        quantity: u16,
    },
    MultiWriteRequest {
        address: u16,
        quantity: u16,
        values: Vec<u16>,
    },
    Exception {
        code: u8,
    },
}

impl PduView {
    pub fn kind(&self) -> &'static str {
        match self {
            PduView::ReadRequest { .. } => "request",
            PduView::BitReply { .. } => "bits",
            PduView::RegisterReply { .. } => "registers",
            PduView::SingleWrite { .. } => "write",
            PduView::MultiWriteAck { .. } => "write ack",
            PduView::MultiWriteRequest { .. } => "write request",
            PduView::Exception { .. } => "exception",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub header: Header,
    pub function: u8,
    pub function_name: &'static str,
    pub view: PduView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Frame(FrameError),
    BodyLength { declared: u16, got: usize },
    Malformed(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Frame(e) => write!(f, "{e}"),
            DecodeError::BodyLength { declared, got } => {
                write!(
                    f,
                    "mbap length {declared} implies {0} pdu bytes, got {got}",
                    declared.saturating_sub(1)
                )
            }
            DecodeError::Malformed(detail) => write!(f, "malformed pdu: {detail}"),
        }
    }
}

impl From<FrameError> for DecodeError {
    fn from(e: FrameError) -> DecodeError {
        DecodeError::Frame(e)
    }
}

pub fn decode_frame(bytes: &[u8]) -> Result<Decoded, DecodeError> {
    let header = Header::decode(bytes)?;
    let pdu = &bytes[HEADER_LEN..];
    if pdu.len() != header.length as usize - 1 {
        return Err(DecodeError::BodyLength {
            declared: header.length,
            got: pdu.len(),
        });
    }
    let function = pdu[0];
    if function & 0x80 != 0 {
        if pdu.len() != 2 {
            return Err(DecodeError::Malformed("exception pdu must be two bytes"));
        }
        let code = pdu[1];
        if exception_label(code).is_none() {
            return Err(DecodeError::Malformed("unknown exception code"));
        }
        let origin = function & 0x7F;
        return Ok(finish(header, origin, PduView::Exception { code }));
    }
    let Some(fc) = FunctionCode::from_id(function) else {
        return Err(DecodeError::Malformed("unsupported function code"));
    };
    let rest = &pdu[1..];
    let view = match fc {
        FunctionCode::ReadCoils
        | FunctionCode::ReadDiscreteInputs
        | FunctionCode::ReadHoldingRegisters
        | FunctionCode::ReadInputRegisters => read_view(fc, rest)?,
        FunctionCode::WriteSingleCoil | FunctionCode::WriteSingleRegister => {
            if rest.len() != 4 {
                return Err(DecodeError::Malformed("single write needs four body bytes"));
            }
            PduView::SingleWrite {
                address: be16(rest, 0),
                value: be16(rest, 2),
            }
        }
        FunctionCode::WriteMultipleCoils | FunctionCode::WriteMultipleRegisters => {
            multi_write_view(fc, rest)?
        }
    };
    Ok(finish(header, function, view))
}

fn finish(header: Header, function: u8, view: PduView) -> Decoded {
    let function_name =
        FunctionCode::from_id(function).map_or("unknown function", FunctionCode::name);
    Decoded {
        header,
        function,
        function_name,
        view,
    }
}

fn read_view(fc: FunctionCode, rest: &[u8]) -> Result<PduView, DecodeError> {
    if rest.len() == 4 {
        return Ok(PduView::ReadRequest {
            start: be16(rest, 0),
            count: be16(rest, 2),
        });
    }
    let Some((&byte_count, data)) = rest.split_first() else {
        return Err(DecodeError::Malformed("empty pdu body"));
    };
    if byte_count as usize != data.len() {
        return Err(DecodeError::Malformed("byte count does not match body"));
    }
    if fc.is_register_read() {
        if byte_count % 2 != 0 {
            return Err(DecodeError::Malformed("register byte count is odd"));
        }
        Ok(PduView::RegisterReply {
            byte_count,
            values: data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_be_bytes(*p))
                .collect(),
        })
    } else {
        Ok(PduView::BitReply {
            byte_count,
            bits: unpack_bits(data, byte_count as usize * 8),
        })
    }
}

fn multi_write_view(fc: FunctionCode, rest: &[u8]) -> Result<PduView, DecodeError> {
    if rest.len() == 4 {
        return Ok(PduView::MultiWriteAck {
            address: be16(rest, 0),
            quantity: be16(rest, 2),
        });
    }
    if rest.len() < 5 {
        return Err(DecodeError::Malformed("multi write body too short"));
    }
    let address = be16(rest, 0);
    let quantity = be16(rest, 2);
    let byte_count = rest[4];
    let data = &rest[5..];
    if byte_count as usize != data.len() {
        return Err(DecodeError::Malformed("byte count does not match body"));
    }
    let values = if fc == FunctionCode::WriteMultipleRegisters {
        if byte_count as usize != quantity as usize * 2 {
            return Err(DecodeError::Malformed(
                "register byte count does not match quantity",
            ));
        }
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect()
    } else {
        if byte_count as usize != (quantity as usize).div_ceil(8) {
            return Err(DecodeError::Malformed(
                "coil byte count does not match quantity",
            ));
        }
        unpack_bits(data, quantity as usize)
            .iter()
            .map(|bit| u16::from(*bit))
            .collect()
    };
    Ok(PduView::MultiWriteRequest {
        address,
        quantity,
        values,
    })
}

fn be16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakesrv;
    use crate::hex;

    #[test]
    fn decodes_read_request_task_frame() {
        let bytes = hex::decode("000100000006010300000001").expect("hex");
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(
            decoded.header,
            Header {
                transaction_id: 1,
                protocol_id: 0,
                length: 6,
                unit_id: 1
            }
        );
        assert_eq!(decoded.view, PduView::ReadRequest { start: 0, count: 1 });
        assert_eq!(decoded.function_name, "read holding registers");
        assert_eq!(decoded.view.kind(), "request");
    }

    #[test]
    fn decodes_register_reply_with_exact_values() {
        let bytes = fakesrv::regs_reply(7, 2, &[0x1234, 0xABCD]);
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::RegisterReply {
                byte_count: 4,
                values: vec![0x1234, 0xABCD]
            }
        );
        assert_eq!(decoded.view.kind(), "registers");
    }

    #[test]
    fn decodes_bit_reply_packed_lsb_first() {
        let bytes = fakesrv::bits_reply(1, 1, &[0xCB]);
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::BitReply {
                byte_count: 1,
                bits: vec![true, true, false, true, false, false, true, true]
            }
        );
    }

    #[test]
    fn decodes_exception_with_label_context() {
        let bytes = fakesrv::exception_reply(3, 1, 3, 2);
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(decoded.view, PduView::Exception { code: 2 });
        assert_eq!(decoded.function, 3);
        assert_eq!(decoded.function_name, "read holding registers");
    }

    #[test]
    fn decodes_single_and_multi_write_frames() {
        let echo = pdu_write_echo();
        let decoded = decode_frame(&echo).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::SingleWrite {
                address: 4,
                value: 1234
            }
        );
        let request = crate::pdu::write_multiple_registers_request(0, &[10, 20, 30]).expect("req");
        let bytes = fakesrv::frame(2, 1, &request);
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::MultiWriteRequest {
                address: 0,
                quantity: 3,
                values: vec![10, 20, 30]
            }
        );
        assert_eq!(decoded.view.kind(), "write request");
        let ack = fakesrv::frame(2, 1, &[0x10, 0x00, 0x00, 0x00, 0x03]);
        let decoded = decode_frame(&ack).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::MultiWriteAck {
                address: 0,
                quantity: 3
            }
        );
    }

    fn pdu_write_echo() -> Vec<u8> {
        fakesrv::frame(5, 1, &crate::pdu::write_single_register_request(4, 1234))
    }

    #[test]
    fn decodes_multi_coil_request_bits() {
        let request =
            crate::pdu::write_multiple_coils_request(0, &[true, false, true]).expect("req");
        let bytes = fakesrv::frame(2, 1, &request);
        let decoded = decode_frame(&bytes).expect("decode");
        assert_eq!(
            decoded.view,
            PduView::MultiWriteRequest {
                address: 0,
                quantity: 3,
                values: vec![1, 0, 1]
            }
        );
    }

    #[test]
    fn rejects_broken_frames() {
        assert_eq!(
            decode_frame(&[0u8; 6]),
            Err(DecodeError::Frame(FrameError::Short { got: 6, need: 7 }))
        );
        let mut bytes = fakesrv::regs_reply(1, 1, &[5]);
        bytes[4] = 0x00;
        bytes[5] = 0x09;
        assert_eq!(
            decode_frame(&bytes),
            Err(DecodeError::BodyLength {
                declared: 9,
                got: 4
            })
        );
        assert_eq!(
            decode_frame(&fakesrv::frame(1, 1, &[0x83, 0x02, 0x00])),
            Err(DecodeError::Malformed("exception pdu must be two bytes"))
        );
        assert_eq!(
            decode_frame(&fakesrv::frame(1, 1, &[0x83, 0x42])),
            Err(DecodeError::Malformed("unknown exception code"))
        );
        assert_eq!(
            decode_frame(&fakesrv::frame(1, 1, &[0x07, 0x00])),
            Err(DecodeError::Malformed("unsupported function code"))
        );
        let mismatch = fakesrv::frame(1, 1, &[0x03, 0x04, 0x00, 0x01]);
        assert_eq!(
            decode_frame(&mismatch),
            Err(DecodeError::Malformed("byte count does not match body"))
        );
    }

    #[test]
    fn decode_error_messages() {
        assert_eq!(
            DecodeError::BodyLength {
                declared: 9,
                got: 4
            }
            .to_string(),
            "mbap length 9 implies 8 pdu bytes, got 4"
        );
        assert_eq!(
            DecodeError::Malformed("register byte count is odd").to_string(),
            "malformed pdu: register byte count is odd"
        );
    }
}
