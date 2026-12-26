use super::{argv, read_out, temp_file};
use crate::cli;
use crate::fakesrv::{self, FakeServer, Rule};
use std::time::{Duration, Instant};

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
