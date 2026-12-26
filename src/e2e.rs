use crate::cli;
use crate::fakesrv::{self, FakeServer, Rule};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn temp_file(name: &str) -> std::path::PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("modbuspoke-e2e-{}-{n}-{name}", std::process::id()))
}

fn read_out(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).expect("read output file")
}

#[test]
fn read_flow_end_to_end_exact_text() {
    let server = FakeServer::single(
        1,
        Rule::Frame(fakesrv::regs_reply(1, 1, &[100, 200, 300, 400, 500])),
    );
    let out = temp_file("read");
    let host = "127.0.0.1";
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "read",
        "--host",
        host,
        "-p",
        &port,
        "-u",
        "1",
        "-f",
        "3",
        "--start",
        "0",
        "--count",
        "5",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    let expected = format!(
        "unit 1 read holding registers start 0 count 5 via {host}:{port}\n0000  100\n0001  200\n0002  300\n0003  400\n0004  500\n"
    );
    assert_eq!(read_out(&out), expected);
}

#[test]
fn read_json_shape_end_to_end() {
    let server = FakeServer::single(2, Rule::Frame(fakesrv::regs_reply(1, 2, &[100, 200])));
    let out = temp_file("readjson");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "read",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "-u",
        "2",
        "-f",
        "4",
        "--start",
        "10",
        "--count",
        "2",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    let expected = format!(
        "{{\"mode\":\"read\",\"host\":\"127.0.0.1\",\"port\":{port},\"unit\":2,\"function\":4,\"function_name\":\"read input registers\",\"start\":10,\"count\":2,\"values\":[{{\"address\":10,\"value\":100}},{{\"address\":11,\"value\":200}}]}}\n"
    );
    assert_eq!(read_out(&out), expected);
}

#[test]
fn read_coils_flow_bits_exact() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::bits_reply(1, 1, &[0xCB, 0x6B])));
    let out = temp_file("bits");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "read",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "-u",
        "1",
        "-f",
        "1",
        "--start",
        "0",
        "--count",
        "10",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    let expected = format!(
        "{{\"mode\":\"read\",\"host\":\"127.0.0.1\",\"port\":{port},\"unit\":1,\"function\":1,\"function_name\":\"read coils\",\"start\":0,\"count\":10,\"values\":[{{\"address\":0,\"value\":1}},{{\"address\":1,\"value\":1}},{{\"address\":2,\"value\":0}},{{\"address\":3,\"value\":1}},{{\"address\":4,\"value\":0}},{{\"address\":5,\"value\":0}},{{\"address\":6,\"value\":1}},{{\"address\":7,\"value\":1}},{{\"address\":8,\"value\":1}},{{\"address\":9,\"value\":1}}]}}\n"
    );
    assert_eq!(read_out(&out), expected);
}

#[test]
fn read_exception_exits_nonzero() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::exception_reply(1, 1, 3, 2)));
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "read",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "-u",
        "1",
        "-f",
        "3",
        "--start",
        "0",
        "--count",
        "5",
    ]));
    assert_eq!(code, 1);
}

#[test]
fn scan_flow_json_and_quiet_text() {
    let rules = HashMap::from([
        (2u8, Rule::Frame(fakesrv::regs_reply(1, 2, &[22]))),
        (5u8, Rule::Frame(fakesrv::regs_reply(1, 5, &[55]))),
        (6u8, Rule::Frame(fakesrv::exception_reply(1, 6, 3, 2))),
    ]);
    let server = FakeServer::start(Rule::Close, rules);
    let out = temp_file("scanjson");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "scan",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--units",
        "1-6",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    let expected = format!(
        "{{\"mode\":\"scan\",\"host\":\"127.0.0.1\",\"port\":{port},\"units\":[{{\"unit\":1,\"status\":\"no response\"}},{{\"unit\":2,\"status\":\"responding\",\"values\":[22]}},{{\"unit\":3,\"status\":\"no response\"}},{{\"unit\":4,\"status\":\"no response\"}},{{\"unit\":5,\"status\":\"responding\",\"values\":[55]}},{{\"unit\":6,\"status\":\"exception\",\"code\":2,\"label\":\"Illegal Data Address\"}}]}}\n"
    );
    assert_eq!(read_out(&out), expected);

    let out = temp_file("scanquiet");
    let code = cli::run(&argv(&[
        "scan",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--units",
        "1-6",
        "-q",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(
        read_out(&out),
        "unit 2 responding: 0000=22\nunit 5 responding: 0000=55\nunit 6 exception 02 (Illegal Data Address)\n"
    );
}

fn echo_server(pdu: Vec<u8>) -> FakeServer {
    FakeServer::single(1, Rule::Frame(fakesrv::frame(1, 1, &pdu)))
}

#[test]
fn write_fc6_roundtrip_echoes_success() {
    let echo = crate::pdu::write_single_register_request(4, 1234);
    let server = echo_server(echo);
    let out = temp_file("write6");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "-u",
        "1",
        "--fc",
        "6",
        "--addr",
        "4",
        "--value",
        "1234",
        "--lab",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(read_out(&out), "ok: register 4 = 1234 (echo confirmed)\n");
}

#[test]
fn write_coil_and_multi_verdicts() {
    let coil = crate::pdu::write_single_coil_request(9, true);
    let server = echo_server(coil);
    let out = temp_file("write5");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--fc",
        "5",
        "--addr",
        "9",
        "--value",
        "1",
        "--lab",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(read_out(&out), "ok: coil 9 = on (echo confirmed)\n");

    let coils = vec![0x0F, 0x00, 0x00, 0x00, 0x03];
    let server = echo_server(coils);
    let out = temp_file("write15");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--fc",
        "15",
        "--addr",
        "0",
        "--values",
        "1,0,1",
        "--lab",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(read_out(&out), "ok: 3 coils at 0 (echo confirmed)\n");

    let regs = vec![0x10, 0x00, 0x00, 0x00, 0x03];
    let server = echo_server(regs);
    let out = temp_file("write16");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--fc",
        "16",
        "--addr",
        "0",
        "--values",
        "10,20,30",
        "--lab",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    let expected = format!(
        "{{\"mode\":\"write\",\"host\":\"127.0.0.1\",\"port\":{port},\"unit\":1,\"function\":16,\"address\":0,\"quantity\":3,\"verdict\":\"ok\"}}\n"
    );
    assert_eq!(read_out(&out), expected);
}

#[test]
fn write_without_lab_flag_is_refused() {
    let server = echo_server(vec![0x06, 0x00, 0x04, 0x04, 0xD2]);
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--fc",
        "6",
        "--addr",
        "4",
        "--value",
        "1234",
    ]));
    assert_eq!(code, 2);
}

#[test]
fn write_exception_verdict_is_json_and_exit_one() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::exception_reply(1, 1, 6, 2)));
    let out = temp_file("writefail");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "write",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--fc",
        "6",
        "--addr",
        "4",
        "--value",
        "1234",
        "--lab",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 1);
    let expected = format!(
        "{{\"mode\":\"write\",\"host\":\"127.0.0.1\",\"port\":{port},\"unit\":1,\"function\":6,\"address\":4,\"value\":1234,\"verdict\":\"exception\",\"code\":2,\"label\":\"Illegal Data Address\"}}\n"
    );
    assert_eq!(read_out(&out), expected);
}

#[test]
fn timeout_error_path_returns_quickly() {
    let server = FakeServer::single(1, Rule::Hang);
    let out = temp_file("timeout");
    let port = server.port().to_string();
    let started = Instant::now();
    let code = cli::run(&argv(&[
        "read",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "-u",
        "1",
        "-f",
        "3",
        "--start",
        "0",
        "--count",
        "1",
        "-t",
        "0.2",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 1);
    assert!(started.elapsed() < Duration::from_millis(1500));
    assert!(!out.exists());
}

#[test]
fn raw_mode_roundtrips_exact_bytes() {
    let response = fakesrv::regs_reply(9, 1, &[0x1234]);
    let server = FakeServer::single(1, Rule::FrameRaw(response.clone()));
    let out = temp_file("raw");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "raw",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--hex",
        "000900000006010300000001",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(
        read_out(&out),
        "response 11 bytes: 0009000000050103021234\n"
    );

    let out = temp_file("rawjson");
    let code = cli::run(&argv(&[
        "raw",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--hex",
        "000900000006010300000001",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(
        read_out(&out),
        "{\"mode\":\"raw\",\"sent\":\"000900000006010300000001\",\"bytes_sent\":12,\"response\":\"0009000000050103021234\",\"bytes_received\":11}\n"
    );
}

#[test]
fn raw_silent_server_reports_no_response() {
    let server = FakeServer::single(1, Rule::Close);
    let out = temp_file("rawclosed");
    let port = server.port().to_string();
    let code = cli::run(&argv(&[
        "raw",
        "--host",
        "127.0.0.1",
        "-p",
        &port,
        "--hex",
        "000100000006010300000001",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(read_out(&out), "no response\n");
}

#[test]
fn decode_mode_offline_exact() {
    let out = temp_file("decodejson");
    let code = cli::run(&argv(&[
        "decode",
        "--hex",
        "000100000006010300000001",
        "--json",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(
        read_out(&out),
        "{\"mode\":\"decode\",\"transaction_id\":1,\"protocol_id\":0,\"length\":6,\"unit_id\":1,\"function\":3,\"function_name\":\"read holding registers\",\"kind\":\"request\",\"start\":0,\"count\":1}\n"
    );

    let out = temp_file("decodeexc");
    let code = cli::run(&argv(&[
        "decode",
        "--hex",
        "000100000003018302",
        "-o",
        out.to_str().expect("path"),
    ]));
    assert_eq!(code, 0);
    assert_eq!(
        read_out(&out),
        "mbap  transaction=1 protocol=0 length=3 unit=1\npdu   exception for function 03: exception 02 (Illegal Data Address)\n"
    );
}

#[test]
fn malformed_input_exits_two() {
    assert_eq!(cli::run(&argv(&["decode", "--hex", "zz"])), 2);
    assert_eq!(cli::run(&argv(&["raw", "--host", "h", "--hex", "abc"])), 2);
    assert_eq!(cli::run(&argv(&["decode", "--hex", "0001"])), 2);
    assert_eq!(
        cli::run(&argv(&["scan", "--host", "h", "--units", "9-7"])),
        2
    );
}

#[test]
fn help_and_version_exit_zero() {
    assert_eq!(cli::run(&argv(&["-h"])), 0);
    assert_eq!(cli::run(&argv(&["--help"])), 0);
    assert_eq!(cli::run(&argv(&["-version"])), 0);
    assert_eq!(cli::run(&argv(&[])), 2);
}
