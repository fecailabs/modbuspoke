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
mod tests;
