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
    let request = crate::pdu::write_multiple_coils_request(0, &[true, false, true]).expect("req");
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
