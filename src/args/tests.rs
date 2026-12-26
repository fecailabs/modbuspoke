use super::*;

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn read_defaults_and_explicit_args() {
    let parsed = parse_args(&argv(&["read", "--host", "10.0.0.5"])).expect("parse");
    let Parsed::Command(Invocation::Read(args), globals) = parsed else {
        panic!("expected read command");
    };
    assert_eq!(
        args,
        ReadArgs {
            fc: FunctionCode::ReadHoldingRegisters,
            start: 0,
            count: 1
        }
    );
    assert_eq!(globals.port, 502);
    assert_eq!(globals.unit, 1);
    assert_eq!(globals.timeout, Duration::from_secs(2));

    let parsed = parse_args(&argv(&[
        "read", "--host", "10.0.0.5", "-p", "1502", "-u", "3", "-f", "1", "--start", "99",
        "--count", "8", "-t", "0.5",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Read(args), globals) = parsed else {
        panic!("expected read command");
    };
    assert_eq!(
        args,
        ReadArgs {
            fc: FunctionCode::ReadCoils,
            start: 99,
            count: 8
        }
    );
    assert_eq!(globals.port, 1502);
    assert_eq!(globals.unit, 3);
    assert_eq!(globals.timeout, Duration::from_millis(500));
}

#[test]
fn write_requires_lab_flag_at_parse_layer() {
    let refused = parse_args(&argv(&[
        "write", "--host", "10.0.0.5", "-u", "1", "--fc", "6", "--addr", "4", "--value", "1234",
    ]))
    .expect_err("must refuse");
    assert_eq!(refused, CliError::LabRequired);
    assert_eq!(
        refused.to_string(),
        "write refused: the --lab flag is required\n  writes change device state on the target. rerun with --lab\n  to confirm the target is an authorised lab device."
    );
    let allowed = parse_args(&argv(&[
        "write", "--host", "10.0.0.5", "-u", "1", "--fc", "6", "--addr", "4", "--value", "1234",
        "--lab",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Write(args), _) = allowed else {
        panic!("expected write command");
    };
    assert_eq!(
        args,
        WriteArgs {
            fc: FunctionCode::WriteSingleRegister,
            address: 4,
            payload: WritePayload::Register(1234)
        }
    );
}

#[test]
fn write_payloads_parse_per_function() {
    let parsed = parse_args(&argv(&[
        "write", "--host", "h", "--fc", "5", "--addr", "2", "--value", "1", "--lab",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Write(args), _) = parsed else {
        panic!("expected write");
    };
    assert_eq!(args.payload, WritePayload::Coil(true));
    assert_eq!(args.fc, FunctionCode::WriteSingleCoil);

    let parsed = parse_args(&argv(&[
        "write", "--host", "h", "--fc", "15", "--addr", "0", "--values", "1,0,1", "--lab",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Write(args), _) = parsed else {
        panic!("expected write");
    };
    assert_eq!(args.payload, WritePayload::Coils(vec![true, false, true]));

    let parsed = parse_args(&argv(&[
        "write",
        "--host",
        "h",
        "--fc",
        "16",
        "--addr",
        "0",
        "--values",
        "10, 20,30",
        "--lab",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Write(args), _) = parsed else {
        panic!("expected write");
    };
    assert_eq!(args.payload, WritePayload::Registers(vec![10, 20, 30]));
}

#[test]
fn write_rejects_bad_fc_and_coil_values() {
    assert!(parse_args(&argv(&[
        "write", "--host", "h", "--fc", "3", "--addr", "0", "--value", "1", "--lab"
    ]))
    .is_err());
    assert!(parse_args(&argv(&[
        "write", "--host", "h", "--fc", "5", "--addr", "0", "--value", "7", "--lab"
    ]))
    .is_err());
    assert!(parse_args(&argv(&["write", "--host", "h", "--addr", "0", "--lab"])).is_err());
    assert!(parse_args(&argv(&["write", "--host", "h", "--fc", "6", "--lab"])).is_err());
    assert!(parse_args(&argv(&["read", "--fc", "6", "--host", "h"])).is_err());
}

#[test]
fn units_parse_ranges_and_lists() {
    let parsed = parse_args(&argv(&["scan", "--host", "h", "--units", "1-16"])).expect("parse");
    let Parsed::Command(Invocation::Scan(args), _) = parsed else {
        panic!("expected scan");
    };
    let expected: Vec<u8> = (1..=16).collect();
    assert_eq!(args.units, expected);

    let parsed = parse_args(&argv(&["scan", "--host", "h", "--units", "5,1-3,7"])).expect("parse");
    let Parsed::Command(Invocation::Scan(args), _) = parsed else {
        panic!("expected scan");
    };
    assert_eq!(args.units, vec![1, 2, 3, 5, 7]);

    assert_eq!(crate::validators::parse_units("247"), Ok(vec![247]));
    assert_eq!(
        crate::validators::parse_units("9-7"),
        Err(CliError::BadUnits("descending range 9-7".to_string()))
    );
    assert_eq!(
        crate::validators::parse_units("0"),
        Err(CliError::BadUnits(
            "unit 0 outside 1-247 (0 is broadcast)".to_string()
        ))
    );
    assert_eq!(
        crate::validators::parse_units("300"),
        Err(CliError::BadUnits(
            "cannot parse unit \"300\" as a number 0-255".to_string()
        ))
    );
}

#[test]
fn raw_and_decode_hex_vectors() {
    let parsed = parse_args(&argv(&[
        "raw",
        "--host",
        "h",
        "--hex",
        "000100000006010300000001",
    ]))
    .expect("parse");
    let Parsed::Command(Invocation::Raw(args), _) = parsed else {
        panic!("expected raw");
    };
    assert_eq!(
        args.frame,
        vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01]
    );

    let parsed =
        parse_args(&argv(&["decode", "--hex", "000100000006010300000001"])).expect("parse");
    let Parsed::Command(Invocation::Decode(args), _) = parsed else {
        panic!("expected decode");
    };
    assert_eq!(args.frame.len(), 12);
}

#[test]
fn malformed_hex_rejected() {
    let odd = parse_args(&argv(&["raw", "--host", "h", "--hex", "abc"]));
    assert_eq!(odd, Err(CliError::BadHex(hex::HexError::OddLength)));
    let bad = parse_args(&argv(&["decode", "--hex", "zz"]));
    assert_eq!(bad, Err(CliError::BadHex(hex::HexError::BadDigit('z'))));
    let empty = parse_args(&argv(&["decode", "--hex", "  "]));
    assert_eq!(empty, Err(CliError::BadHex(hex::HexError::Empty)));
    let short = parse_args(&argv(&["raw", "--host", "h", "--hex", "0001"]));
    assert!(matches!(short, Err(CliError::Usage(_))));
    let bad_length = parse_args(&argv(&[
        "raw",
        "--host",
        "h",
        "--hex",
        "000100000009010300000001",
    ]));
    assert!(matches!(bad_length, Err(CliError::Usage(_))));
}

#[test]
fn usage_errors() {
    assert_eq!(
        parse_args(&argv(&["read", "-p", "502"])),
        Err(CliError::MissingFlag("--host"))
    );
    assert_eq!(
        parse_args(&argv(&["read", "--host", "h", "-p", "abc"])),
        Err(CliError::BadNumber {
            flag: "-p",
            value: "abc".to_string(),
            want: "tcp port"
        })
    );
    assert_eq!(
        parse_args(&argv(&["read", "--host", "h", "-u", "0"])),
        Err(CliError::Usage(
            "unit id 0 is the broadcast address; use 1-247".to_string()
        ))
    );
    assert!(matches!(
        parse_args(&argv(&["read", "--host"])),
        Err(CliError::MissingValue("--host"))
    ));
    assert!(matches!(
        parse_args(&argv(&["read", "--host", "h", "--bogus"])),
        Err(CliError::UnknownFlag(_))
    ));
    assert!(matches!(
        parse_args(&argv(&["frobnicate"])),
        Err(CliError::UnknownMode(_))
    ));
    assert!(matches!(parse_args(&argv(&[])), Err(CliError::Usage(_))));
}

#[test]
fn help_and_version_parse() {
    assert_eq!(parse_args(&argv(&["-h"])), Ok(Parsed::Help));
    assert_eq!(parse_args(&argv(&["--help"])), Ok(Parsed::Help));
    assert_eq!(parse_args(&argv(&["-version"])), Ok(Parsed::Version));
    assert_eq!(parse_args(&argv(&["--version"])), Ok(Parsed::Version));
}

#[test]
fn output_flags_reach_globals() {
    let parsed = parse_args(&argv(&[
        "read",
        "--host",
        "h",
        "--json",
        "-q",
        "-nc",
        "-o",
        "/tmp/out.json",
        "--lab",
    ]))
    .expect("parse");
    let Parsed::Command(_, globals) = parsed else {
        panic!("expected command");
    };
    assert!(globals.json);
    assert!(globals.quiet);
    assert!(globals.no_color);
    assert!(globals.lab);
    assert_eq!(globals.out, Some(PathBuf::from("/tmp/out.json")));
}
