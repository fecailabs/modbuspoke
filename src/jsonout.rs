use crate::decode::{Decoded, PduView};
use crate::exceptions::exception_label;
use crate::output::{ReadOutput, WriteKind, WriteVerdict};
use crate::scan::{ScanEntry, ScanOutcome};

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn obj(fields: &[String]) -> String {
    format!("{{{}}}", fields.join(","))
}

fn num(name: &str, value: impl std::fmt::Display) -> String {
    format!("\"{name}\":{value}")
}

fn text(name: &str, value: &str) -> String {
    format!("\"{name}\":\"{}\"", escape(value))
}

fn lit(name: &str, value: &str) -> String {
    format!("\"{name}\":{value}")
}

fn array(name: &str, items: &[String]) -> String {
    format!("\"{name}\":[{}]", items.join(","))
}

pub fn read(view: &ReadOutput) -> String {
    let rows: Vec<String> = view
        .rows
        .iter()
        .map(|(address, value)| obj(&[num("address", address), num("value", value)]))
        .collect();
    obj(&[
        text("mode", "read"),
        text("host", &view.host),
        num("port", view.port),
        num("unit", view.unit),
        num("function", view.fc.id()),
        text("function_name", view.fc.name()),
        num("start", view.start),
        num("count", view.rows.len()),
        array("values", &rows),
    ])
}

pub fn write(
    host: &str,
    port: u16,
    unit: u8,
    function: u8,
    kind: &WriteKind,
    verdict: &WriteVerdict,
) -> String {
    let mut fields = vec![
        text("mode", "write"),
        text("host", host),
        num("port", port),
        num("unit", unit),
        num("function", function),
    ];
    match kind {
        WriteKind::SingleCoil { address, on } => {
            fields.push(num("address", address));
            fields.push(num("value", u16::from(*on)));
        }
        WriteKind::SingleRegister { address, value } => {
            fields.push(num("address", address));
            fields.push(num("value", value));
        }
        WriteKind::MultiCoil { address, quantity } => {
            fields.push(num("address", address));
            fields.push(num("quantity", quantity));
        }
        WriteKind::MultiRegister { address, quantity } => {
            fields.push(num("address", address));
            fields.push(num("quantity", quantity));
        }
    }
    match verdict {
        WriteVerdict::Ok => fields.push(text("verdict", "ok")),
        WriteVerdict::Exception(code) => {
            fields.push(text("verdict", "exception"));
            fields.push(num("code", code));
            fields.push(text(
                "label",
                exception_label(*code).unwrap_or("unknown exception code"),
            ));
        }
        WriteVerdict::EchoMismatch { sent, got } => {
            fields.push(text("verdict", "echo mismatch"));
            fields.push(text("sent", &format!("{}={}", sent.0, sent.1)));
            fields.push(text("got", &format!("{}={}", got.0, got.1)));
        }
    }
    obj(&fields)
}

pub fn scan(host: &str, port: u16, entries: &[ScanEntry]) -> String {
    let units: Vec<String> = entries
        .iter()
        .map(|entry| {
            let mut fields = vec![num("unit", entry.unit)];
            match &entry.outcome {
                ScanOutcome::Responding { values } => {
                    fields.push(text("status", "responding"));
                    let rendered: Vec<String> =
                        values.iter().map(|value| value.to_string()).collect();
                    fields.push(array("values", &rendered));
                }
                ScanOutcome::Exception(exception) => {
                    fields.push(text("status", "exception"));
                    fields.push(num("code", exception.code));
                    fields.push(text("label", exception.label()));
                }
                ScanOutcome::NoResponse => fields.push(text("status", "no response")),
            }
            obj(&fields)
        })
        .collect();
    obj(&[
        text("mode", "scan"),
        text("host", host),
        num("port", port),
        array("units", &units),
    ])
}

pub fn raw(sent: &[u8], response: Option<&[u8]>) -> String {
    let response_field = match response {
        Some(bytes) => lit("response", &format!("\"{}\"", crate::hex::encode(bytes))),
        None => lit("response", "null"),
    };
    let received = response.map_or(0, |bytes| bytes.len());
    obj(&[
        text("mode", "raw"),
        lit("sent", &format!("\"{}\"", crate::hex::encode(sent))),
        num("bytes_sent", sent.len()),
        response_field,
        num("bytes_received", received),
    ])
}

pub fn decode(decoded: &Decoded) -> String {
    let mut fields = vec![
        text("mode", "decode"),
        num("transaction_id", decoded.header.transaction_id),
        num("protocol_id", decoded.header.protocol_id),
        num("length", decoded.header.length),
        num("unit_id", decoded.header.unit_id),
        num("function", decoded.function),
        text("function_name", decoded.function_name),
    ];
    match &decoded.view {
        PduView::ReadRequest { start, count } => {
            fields.push(text("kind", "request"));
            fields.push(num("start", start));
            fields.push(num("count", count));
        }
        PduView::BitReply { byte_count, bits } => {
            fields.push(text("kind", "bits"));
            fields.push(num("byte_count", byte_count));
            let rendered: Vec<String> =
                bits.iter().map(|bit| u16::from(*bit).to_string()).collect();
            fields.push(array("bits", &rendered));
        }
        PduView::RegisterReply { byte_count, values } => {
            fields.push(text("kind", "registers"));
            fields.push(num("byte_count", byte_count));
            let rendered: Vec<String> = values.iter().map(|value| value.to_string()).collect();
            fields.push(array("values", &rendered));
        }
        PduView::SingleWrite { address, value } => {
            fields.push(text("kind", "write"));
            fields.push(num("address", address));
            fields.push(num("value", value));
        }
        PduView::MultiWriteAck { address, quantity } => {
            fields.push(text("kind", "write ack"));
            fields.push(num("address", address));
            fields.push(num("quantity", quantity));
        }
        PduView::MultiWriteRequest {
            address,
            quantity,
            values,
        } => {
            fields.push(text("kind", "write request"));
            fields.push(num("address", address));
            fields.push(num("quantity", quantity));
            let rendered: Vec<String> = values.iter().map(|value| value.to_string()).collect();
            fields.push(array("values", &rendered));
        }
        PduView::Exception { code } => {
            fields.push(text("kind", "exception"));
            fields.push(num("code", code));
            fields.push(text(
                "label",
                exception_label(*code).unwrap_or("unknown exception code"),
            ));
        }
    }
    obj(&fields)
}

#[cfg(test)]
mod tests;
