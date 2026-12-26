use crate::codes::FunctionCode;
use crate::decode::Decoded;
use crate::exceptions::exception_label;
use crate::scan::{ScanEntry, ScanOutcome};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOutput {
    pub host: String,
    pub port: u16,
    pub unit: u8,
    pub fc: FunctionCode,
    pub start: u16,
    pub rows: Vec<(u16, u16)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteKind {
    SingleCoil { address: u16, on: bool },
    SingleRegister { address: u16, value: u16 },
    MultiCoil { address: u16, quantity: usize },
    MultiRegister { address: u16, quantity: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteVerdict {
    Ok,
    Exception(u8),
    EchoMismatch { sent: (u16, u16), got: (u16, u16) },
}

pub fn render_read(view: &ReadOutput, quiet: bool) -> String {
    let mut out = String::new();
    if !quiet {
        let _ = writeln!(
            out,
            "unit {} {} start {} count {} via {}:{}",
            view.unit,
            view.fc.name(),
            view.start,
            view.rows.len(),
            view.host,
            view.port
        );
    }
    for (address, value) in &view.rows {
        let _ = writeln!(out, "{address:04}  {value}");
    }
    out
}

pub fn render_write(kind: &WriteKind, verdict: &WriteVerdict, quiet: bool, color: bool) -> String {
    let line = match verdict {
        WriteVerdict::Ok => paint(color, "32", &ok_line(kind, quiet)),
        WriteVerdict::Exception(code) => paint(color, "31", &exception_line(*code, quiet)),
        WriteVerdict::EchoMismatch { sent, got } => {
            paint(color, "31", &mismatch_line(*sent, *got, quiet))
        }
    };
    let mut out = line;
    out.push('\n');
    out
}

fn ok_line(kind: &WriteKind, quiet: bool) -> String {
    if quiet {
        return "ok".to_string();
    }
    match kind {
        WriteKind::SingleCoil { address, on } => {
            format!(
                "ok: coil {address} = {} (echo confirmed)",
                if *on { "on" } else { "off" }
            )
        }
        WriteKind::SingleRegister { address, value } => {
            format!("ok: register {address} = {value} (echo confirmed)")
        }
        WriteKind::MultiCoil { address, quantity } => {
            format!("ok: {quantity} coils at {address} (echo confirmed)")
        }
        WriteKind::MultiRegister { address, quantity } => {
            format!("ok: {quantity} registers at {address} (echo confirmed)")
        }
    }
}

pub fn exception_line(code: u8, quiet: bool) -> String {
    let label = exception_label(code).unwrap_or("unknown exception code");
    if quiet {
        format!("exception {code:02x}")
    } else {
        format!("exception {code:02x} ({label})")
    }
}

fn mismatch_line(sent: (u16, u16), got: (u16, u16), quiet: bool) -> String {
    let detail = format!("echo mismatch: sent {}={}", sent.0, sent.1);
    if quiet {
        return "echo mismatch".to_string();
    }
    format!("{detail}, got {}={}", got.0, got.1)
}

pub fn render_scan(
    entries: &[ScanEntry],
    host: &str,
    port: u16,
    quiet: bool,
    color: bool,
) -> String {
    let mut out = String::new();
    if !quiet {
        let _ = writeln!(out, "scan {}:{}", host, port);
    }
    for entry in entries {
        let line = match &entry.outcome {
            ScanOutcome::Responding { values } => {
                let cells: Vec<String> = values
                    .iter()
                    .enumerate()
                    .map(|(offset, value)| format!("{:04}={}", offset as u16, value))
                    .collect();
                paint(
                    color,
                    "32",
                    &format!("unit {} responding: {}", entry.unit, cells.join(",")),
                )
            }
            ScanOutcome::Exception(exception) => paint(
                color,
                "31",
                &format!(
                    "unit {} {}",
                    entry.unit,
                    exception_line(exception.code, false)
                ),
            ),
            ScanOutcome::NoResponse => {
                if quiet {
                    continue;
                }
                paint(color, "90", &format!("unit {} no response", entry.unit))
            }
        };
        let _ = writeln!(out, "{line}");
    }
    out
}

pub fn render_raw(response: Option<&[u8]>, quiet: bool) -> String {
    let mut out = String::new();
    match response {
        Some(bytes) => {
            let encoded = crate::hex::encode(bytes);
            if quiet {
                out.push_str(&encoded);
                out.push('\n');
            } else {
                let _ = writeln!(out, "response {} bytes: {}", bytes.len(), encoded);
            }
        }
        None => {
            if !quiet {
                let _ = writeln!(out, "no response");
            }
        }
    }
    out
}

pub fn render_decode(decoded: &Decoded, quiet: bool) -> String {
    let mut out = String::new();
    if !quiet {
        let _ = writeln!(
            out,
            "mbap  transaction={} protocol={} length={} unit={}",
            decoded.header.transaction_id,
            decoded.header.protocol_id,
            decoded.header.length,
            decoded.header.unit_id
        );
    }
    match &decoded.view {
        crate::decode::PduView::ReadRequest { start, count } => {
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) request start={} count={}",
                decoded.function, decoded.function_name, start, count
            );
        }
        crate::decode::PduView::BitReply { byte_count, bits } => {
            let rendered: String = bits
                .iter()
                .map(|bit| if *bit { '1' } else { '0' })
                .collect();
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) response byte_count={}",
                decoded.function, decoded.function_name, byte_count
            );
            let _ = writeln!(out, "      bits={rendered}");
        }
        crate::decode::PduView::RegisterReply { byte_count, values } => {
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) response byte_count={}",
                decoded.function, decoded.function_name, byte_count
            );
            for (offset, value) in values.iter().enumerate() {
                let _ = writeln!(out, "      {:04}={}", offset, value);
            }
        }
        crate::decode::PduView::SingleWrite { address, value } => {
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) address={} value={}",
                decoded.function, decoded.function_name, address, value
            );
        }
        crate::decode::PduView::MultiWriteAck { address, quantity } => {
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) address={} quantity={}",
                decoded.function, decoded.function_name, address, quantity
            );
        }
        crate::decode::PduView::MultiWriteRequest {
            address,
            quantity,
            values,
        } => {
            let _ = writeln!(
                out,
                "pdu   function={:02x} ({}) address={} quantity={}",
                decoded.function, decoded.function_name, address, quantity
            );
            let rendered: Vec<String> = values.iter().map(|value| value.to_string()).collect();
            let _ = writeln!(out, "      values={}", rendered.join(","));
        }
        crate::decode::PduView::Exception { code } => {
            let _ = writeln!(
                out,
                "pdu   exception for function {:02x}: {}",
                decoded.function,
                exception_line(*code, false)
            );
        }
    }
    out
}

pub fn emit(text: &mut String, out: Option<&Path>) -> std::io::Result<()> {
    if !text.ends_with('\n') && !text.is_empty() {
        text.push('\n');
    }
    match out {
        Some(path) => std::fs::write(path, text.as_bytes()),
        None => std::io::stdout().write_all(text.as_bytes()),
    }
}

fn paint(enabled: bool, code: &str, text: &str) -> String {
    if enabled {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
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
        let path =
            std::env::temp_dir().join(format!("modbuspoke-emit-test-{}", std::process::id()));
        let mut text = String::from("hello");
        emit(&mut text, Some(&path)).expect("emit");
        let written = std::fs::read_to_string(&path).expect("read");
        assert_eq!(written, "hello\n");
        std::fs::remove_file(&path).ok();
    }
}
