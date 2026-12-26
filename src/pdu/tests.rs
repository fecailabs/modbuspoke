use super::*;
use crate::codes::{FunctionCode, READ_HOLDING_REGISTERS_ID};
use crate::exceptions::{exception_label, Exception};

fn regs(values: &[u16]) -> Vec<u8> {
    let mut pdu = vec![READ_HOLDING_REGISTERS_ID, (values.len() * 2) as u8];
    for value in values {
        pdu.extend_from_slice(&value.to_be_bytes());
    }
    pdu
}

#[test]
fn read_request_matches_task_vector() {
    let request = read_request(FunctionCode::ReadHoldingRegisters, 0, 1).expect("request");
    assert_eq!(request, [0x03, 0x00, 0x00, 0x00, 0x01]);
    let frame = crate::mbap::Header::new(1, 1, request.len()).encode();
    let mut full = Vec::from(frame);
    full.extend_from_slice(&request);
    assert_eq!(crate::hex::encode(&full), "000100000006010300000001");
}

#[test]
fn read_request_rejects_out_of_range_counts() {
    assert_eq!(
        read_request(FunctionCode::ReadHoldingRegisters, 0, 0),
        Err(PduError::CountOutOfRange {
            fc: 3,
            count: 0,
            max: 125
        })
    );
    assert_eq!(
        read_request(FunctionCode::ReadHoldingRegisters, 0, 126)
            .unwrap_err()
            .to_string(),
        "function 3 count 126 outside 1..=125"
    );
    assert!(read_request(FunctionCode::ReadCoils, 0, 2000).is_ok());
    assert!(read_request(FunctionCode::ReadCoils, 0, 2001).is_err());
}

#[test]
fn parses_canned_register_response_exact() {
    let canned = [0x03, 0x06, 0x12, 0x34, 0xAB, 0xCD, 0x00, 0x01];
    assert_eq!(
        parse_response(&canned),
        Ok(Response::Registers(vec![0x1234, 0xABCD, 0x0001]))
    );
    assert_eq!(
        parse_response(&regs(&[100, 200, 300])),
        Ok(Response::Registers(vec![100, 200, 300]))
    );
}

#[test]
fn parses_canned_coil_response_lsb_first_exact() {
    let canned = [0x01, 0x02, 0xCB, 0x6B];
    assert_eq!(
        parse_response(&canned),
        Ok(Response::Bits(vec![
            true, true, false, true, false, false, true, true, true, true, false, true, false,
            true, true, false
        ]))
    );
}

#[test]
fn pack_unpack_roundtrip_lsb_first() {
    let bits = [true, true, false, true, false, false, true, true];
    assert_eq!(pack_bits(&bits), vec![0xCB]);
    assert_eq!(unpack_bits(&[0xCB], 8), bits);
    assert_eq!(
        unpack_bits(&[0xCB, 0x6B], 10),
        [&bits[0..8], &[true, true]].concat()
    );
}

#[test]
fn parses_exception_and_all_standard_labels() {
    assert_eq!(
        parse_response(&[0x83, 0x02]),
        Ok(Response::Exception(Exception {
            function: 3,
            code: 2
        }))
    );
    let expected = [
        "Illegal Function",
        "Illegal Data Address",
        "Illegal Data Value",
        "Server Device Failure",
        "Acknowledge",
        "Server Device Busy",
        "Negative Acknowledge",
        "Memory Parity Error",
        "Reserved",
        "Gateway Path Unavailable",
        "Gateway Target Device Failed To Respond",
    ];
    for (index, label) in expected.iter().enumerate() {
        let code = (index + 1) as u8;
        assert_eq!(exception_label(code), Some(*label));
        let parsed = parse_response(&[0x83, code]).expect("parse");
        assert_eq!(parsed.kind(), "exception");
    }
    assert_eq!(exception_label(0x0C), None);
    assert_eq!(
        Exception {
            function: 3,
            code: 99
        }
        .label(),
        "unknown exception code"
    );
}

#[test]
fn write_request_vectors_exact() {
    assert_eq!(
        write_single_coil_request(4, true),
        [0x05, 0x00, 0x04, 0xFF, 0x00]
    );
    assert_eq!(
        write_single_coil_request(4, false),
        [0x05, 0x00, 0x04, 0x00, 0x00]
    );
    assert_eq!(
        write_single_register_request(4, 1234),
        [0x06, 0x00, 0x04, 0x04, 0xD2]
    );
    assert_eq!(
        write_multiple_coils_request(0, &[true, false, true]).expect("request"),
        [0x0F, 0x00, 0x00, 0x00, 0x03, 0x01, 0x05]
    );
    assert_eq!(
        write_multiple_registers_request(0, &[10, 20, 30]).expect("request"),
        [0x10, 0x00, 0x00, 0x00, 0x03, 0x06, 0x00, 0x0A, 0x00, 0x14, 0x00, 0x1E]
    );
}

#[test]
fn write_requests_reject_empty_and_oversized() {
    assert!(write_multiple_coils_request(0, &[]).is_err());
    assert!(write_multiple_registers_request(0, &[0u16; 124]).is_err());
    assert!(write_multiple_registers_request(0, &[0u16; 123]).is_ok());
    assert!(write_multiple_coils_request(0, &[false; 1968]).is_ok());
}

#[test]
fn parses_write_echoes() {
    assert_eq!(
        parse_response(&[0x06, 0x00, 0x04, 0x04, 0xD2]),
        Ok(Response::WriteSingle {
            address: 4,
            value: 1234
        })
    );
    assert_eq!(
        parse_response(&[0x10, 0x00, 0x00, 0x00, 0x03]),
        Ok(Response::WriteMultiple {
            address: 0,
            quantity: 3
        })
    );
    assert_eq!(
        parse_response(&[0x05, 0x00, 0x04, 0xFF, 0x00]),
        Ok(Response::WriteSingle {
            address: 4,
            value: 0xFF00
        })
    );
}

#[test]
fn rejects_malformed_pdus() {
    assert_eq!(parse_response(&[]), Err(PduError::ShortPdu));
    assert_eq!(
        parse_response(&[0x07, 0x00]),
        Err(PduError::UnknownFunction(7))
    );
    assert_eq!(
        parse_response(&[0x83, 0x02, 0x00]),
        Err(PduError::TrailingBytes(1))
    );
    assert_eq!(
        parse_response(&[0x03, 0x06, 0x00, 0x01]),
        Err(PduError::BadByteCount {
            declared: 6,
            got: 2
        })
    );
    assert_eq!(
        parse_response(&[0x03, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00]),
        Err(PduError::OddRegisterBytes(5))
    );
    assert_eq!(
        parse_response(&[0x05, 0x00, 0x04, 0x12, 0x34]),
        Err(PduError::BadCoilValue(0x1234))
    );
    assert_eq!(
        parse_response(&[0x06, 0x00, 0x04]),
        Err(PduError::BodyLength(2))
    );
}
