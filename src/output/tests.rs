use super::*;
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
fn read_text_has_header_and_addressed_rows() {
    assert_eq!(
        render_read(&read_view(), false),
        "unit 1 read holding registers start 0 count 2 via 127.0.0.1:502\n0000  100\n0001  200\n"
    );
}

#[test]
fn read_quiet_drops_header() {
    assert_eq!(render_read(&read_view(), true), "0000  100\n0001  200\n");
}

#[test]
fn write_text_lines_exact() {
    let coil = WriteKind::SingleCoil {
        address: 4,
        on: true,
    };
    assert_eq!(
        render_write(&coil, &WriteVerdict::Ok, false, false),
        "ok: coil 4 = on (echo confirmed)\n"
    );
    let reg = WriteKind::SingleRegister {
        address: 4,
        value: 1234,
    };
    assert_eq!(
        render_write(&reg, &WriteVerdict::Ok, false, false),
        "ok: register 4 = 1234 (echo confirmed)\n"
    );
    let multi = WriteKind::MultiRegister {
        address: 0,
        quantity: 3,
    };
    assert_eq!(
        render_write(&multi, &WriteVerdict::Ok, false, false),
        "ok: 3 registers at 0 (echo confirmed)\n"
    );
    assert_eq!(render_write(&reg, &WriteVerdict::Ok, true, false), "ok\n");
}

#[test]
fn exception_lines_exact() {
    assert_eq!(
        exception_line(2, false),
        "exception 02 (Illegal Data Address)"
    );
    assert_eq!(exception_line(2, true), "exception 02");
    assert_eq!(
        exception_line(0x63, false),
        "exception 63 (unknown exception code)"
    );
}

#[test]
fn mismatch_lines_exact() {
    assert_eq!(
        render_write(
            &WriteKind::SingleRegister {
                address: 4,
                value: 1234
            },
            &WriteVerdict::EchoMismatch {
                sent: (4, 1234),
                got: (4, 5)
            },
            false,
            false
        ),
        "echo mismatch: sent 4=1234, got 4=5\n"
    );
    assert_eq!(
        render_write(
            &WriteKind::SingleRegister {
                address: 4,
                value: 1234
            },
            &WriteVerdict::EchoMismatch {
                sent: (4, 1234),
                got: (4, 5)
            },
            true,
            false
        ),
        "echo mismatch\n"
    );
}

#[test]
fn scan_text_lines_exact() {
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
        render_scan(&entries, "10.0.0.5", 502, false, false),
        "scan 10.0.0.5:502\nunit 1 responding: 0000=42\nunit 2 exception 02 (Illegal Data Address)\nunit 3 no response\n"
    );
    assert_eq!(
        render_scan(&entries, "10.0.0.5", 502, true, false),
        "unit 1 responding: 0000=42\nunit 2 exception 02 (Illegal Data Address)\n"
    );
}

#[test]
fn color_codes_wrap_status() {
    let entries = vec![ScanEntry {
        unit: 1,
        outcome: ScanOutcome::Responding { values: vec![1] },
    }];
    let colored = render_scan(&entries, "h", 502, true, true);
    assert!(colored.contains("\x1b[32munit 1 responding: 0000=1\x1b[0m"));
}

#[test]
fn raw_lines_exact() {
    assert_eq!(
        render_raw(Some(&[0x00, 0x01, 0xAB]), false),
        "response 3 bytes: 0001ab\n"
    );
    assert_eq!(render_raw(Some(&[0xAB]), true), "ab\n");
    assert_eq!(render_raw(None, false), "no response\n");
    assert_eq!(render_raw(None, true), "");
}

#[test]
fn emit_writes_file_with_newline() {
    let path = std::env::temp_dir().join(format!("modbuspoke-emit-test-{}", std::process::id()));
    let mut text = String::from("hello");
    emit(&mut text, Some(&path)).expect("emit");
    let written = std::fs::read_to_string(&path).expect("read");
    assert_eq!(written, "hello\n");
    std::fs::remove_file(&path).ok();
}
