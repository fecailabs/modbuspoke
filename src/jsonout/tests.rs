use super::*;
use crate::codes::FunctionCode;
use crate::exceptions::Exception;

fn read_view() -> ReadOutput {
    ReadOutput {
        host: "127.0.0.1".to_string(),
        port: 502,
        unit: 1,
        fc: FunctionCode::ReadHoldingRegisters,
        start: 0,
        rows: vec![(0, 100), (1, 200)],
    }
}

#[test]
fn read_json_shape_exact() {
    assert_eq!(
        read(&read_view()),
        "{\"mode\":\"read\",\"host\":\"127.0.0.1\",\"port\":502,\"unit\":1,\"function\":3,\"function_name\":\"read holding registers\",\"start\":0,\"count\":2,\"values\":[{\"address\":0,\"value\":100},{\"address\":1,\"value\":200}]}"
    );
}

#[test]
fn write_json_shapes_exact() {
    assert_eq!(
        write(
            "127.0.0.1",
            502,
            1,
            6,
            &WriteKind::SingleRegister {
                address: 4,
                value: 1234
            },
            &WriteVerdict::Ok
        ),
        "{\"mode\":\"write\",\"host\":\"127.0.0.1\",\"port\":502,\"unit\":1,\"function\":6,\"address\":4,\"value\":1234,\"verdict\":\"ok\"}"
    );
    assert_eq!(
        write(
            "127.0.0.1",
            502,
            1,
            3,
            &WriteKind::SingleRegister {
                address: 4,
                value: 1234
            },
            &WriteVerdict::Exception(2)
        ),
        "{\"mode\":\"write\",\"host\":\"127.0.0.1\",\"port\":502,\"unit\":1,\"function\":3,\"address\":4,\"value\":1234,\"verdict\":\"exception\",\"code\":2,\"label\":\"Illegal Data Address\"}"
    );
    assert_eq!(
        write(
            "127.0.0.1",
            502,
            1,
            5,
            &WriteKind::SingleCoil {
                address: 4,
                on: true
            },
            &WriteVerdict::Ok
        ),
        "{\"mode\":\"write\",\"host\":\"127.0.0.1\",\"port\":502,\"unit\":1,\"function\":5,\"address\":4,\"value\":1,\"verdict\":\"ok\"}"
    );
    assert_eq!(
        write(
            "h",
            502,
            1,
            16,
            &WriteKind::MultiRegister {
                address: 0,
                quantity: 3
            },
            &WriteVerdict::EchoMismatch {
                sent: (0, 3),
                got: (0, 2)
            }
        ),
        "{\"mode\":\"write\",\"host\":\"h\",\"port\":502,\"unit\":1,\"function\":16,\"address\":0,\"quantity\":3,\"verdict\":\"echo mismatch\",\"sent\":\"0=3\",\"got\":\"0=2\"}"
    );
}

#[test]
fn scan_json_shapes_exact() {
    let entries = vec![
        ScanEntry {
            unit: 1,
            outcome: ScanOutcome::Responding { values: vec![42] },
        },
        ScanEntry {
            unit: 2,
            outcome: ScanOutcome::Exception(Exception {
                function: 3,
                code: 2,
            }),
        },
        ScanEntry {
            unit: 3,
            outcome: ScanOutcome::NoResponse,
        },
    ];
    assert_eq!(
        scan("10.0.0.5", 502, &entries),
        "{\"mode\":\"scan\",\"host\":\"10.0.0.5\",\"port\":502,\"units\":[{\"unit\":1,\"status\":\"responding\",\"values\":[42]},{\"unit\":2,\"status\":\"exception\",\"code\":2,\"label\":\"Illegal Data Address\"},{\"unit\":3,\"status\":\"no response\"}]}"
    );
}

#[test]
fn raw_json_shapes_exact() {
    let sent = [
        0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01,
    ];
    assert_eq!(
        raw(&sent, Some(&[0x01, 0x02, 0xAB, 0xCD])),
        "{\"mode\":\"raw\",\"sent\":\"000100000006010300000001\",\"bytes_sent\":12,\"response\":\"0102abcd\",\"bytes_received\":4}"
    );
    assert_eq!(
        raw(&sent, None),
        "{\"mode\":\"raw\",\"sent\":\"000100000006010300000001\",\"bytes_sent\":12,\"response\":null,\"bytes_received\":0}"
    );
}

#[test]
fn decode_json_shapes_exact() {
    let decoded = Decoded {
        header: crate::mbap::Header {
            transaction_id: 1,
            protocol_id: 0,
            length: 6,
            unit_id: 1,
        },
        function: 3,
        function_name: "read holding registers",
        view: PduView::ReadRequest { start: 0, count: 1 },
    };
    assert_eq!(
        decode(&decoded),
        "{\"mode\":\"decode\",\"transaction_id\":1,\"protocol_id\":0,\"length\":6,\"unit_id\":1,\"function\":3,\"function_name\":\"read holding registers\",\"kind\":\"request\",\"start\":0,\"count\":1}"
    );
    let reply = Decoded {
        header: crate::mbap::Header {
            transaction_id: 1,
            protocol_id: 0,
            length: 5,
            unit_id: 1,
        },
        function: 1,
        function_name: "read coils",
        view: PduView::BitReply {
            byte_count: 1,
            bits: vec![true, false, true],
        },
    };
    assert_eq!(
        decode(&reply),
        "{\"mode\":\"decode\",\"transaction_id\":1,\"protocol_id\":0,\"length\":5,\"unit_id\":1,\"function\":1,\"function_name\":\"read coils\",\"kind\":\"bits\",\"byte_count\":1,\"bits\":[1,0,1]}"
    );
    let failure = Decoded {
        header: crate::mbap::Header {
            transaction_id: 3,
            protocol_id: 0,
            length: 3,
            unit_id: 1,
        },
        function: 3,
        function_name: "read holding registers",
        view: PduView::Exception { code: 2 },
    };
    assert_eq!(
        decode(&failure),
        "{\"mode\":\"decode\",\"transaction_id\":3,\"protocol_id\":0,\"length\":3,\"unit_id\":1,\"function\":3,\"function_name\":\"read holding registers\",\"kind\":\"exception\",\"code\":2,\"label\":\"Illegal Data Address\"}"
    );
}

#[test]
fn escapes_control_characters_and_quotes() {
    assert_eq!(escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    assert_eq!(escape("\t\x01"), "\\t\\u0001");
}
