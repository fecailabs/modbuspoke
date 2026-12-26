use crate::args::CliError;
use crate::hex;
use crate::mbap::{HEADER_LEN, MAX_LENGTH};

pub fn coil_value(value: u16) -> Result<bool, CliError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(CliError::Usage(format!(
            "fc5 coil value must be 0 or 1, got {other}"
        ))),
    }
}

pub fn coil_list(raw: &str) -> Result<Vec<bool>, CliError> {
    let values = register_list(raw)?;
    let mut bits = Vec::with_capacity(values.len());
    for value in values {
        match value {
            0 => bits.push(false),
            1 => bits.push(true),
            other => {
                return Err(CliError::Usage(format!(
                    "fc15 coil values must be 0 or 1, got {other}"
                )));
            }
        }
    }
    Ok(bits)
}

pub fn register_list(raw: &str) -> Result<Vec<u16>, CliError> {
    let mut values = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(CliError::Usage("empty value in list".to_string()));
        }
        let value = part.parse::<u16>().map_err(|_| CliError::BadNumber {
            flag: "--values",
            value: part.to_string(),
            want: "register value 0-65535",
        })?;
        values.push(value);
    }
    if values.is_empty() {
        return Err(CliError::Usage("empty value list".to_string()));
    }
    Ok(values)
}

pub fn parse_units(spec: &str) -> Result<Vec<u8>, CliError> {
    let mut units = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        let (first, last) = match part.split_once('-') {
            Some((a, b)) => (parse_unit(a)?, parse_unit(b)?),
            None => {
                let unit = parse_unit(part)?;
                (unit, unit)
            }
        };
        if first > last {
            return Err(CliError::BadUnits(format!(
                "descending range {first}-{last}"
            )));
        }
        units.extend(first..=last);
    }
    units.sort_unstable();
    units.dedup();
    if units.is_empty() {
        return Err(CliError::BadUnits("empty unit list".to_string()));
    }
    Ok(units)
}

fn parse_unit(raw: &str) -> Result<u8, CliError> {
    if raw.is_empty() {
        return Err(CliError::BadUnits("empty unit in list".to_string()));
    }
    let unit = raw
        .parse::<u8>()
        .map_err(|_| CliError::BadUnits(format!("cannot parse unit {raw:?} as a number 0-255")))?;
    if unit == 0 || unit > 247 {
        return Err(CliError::BadUnits(format!(
            "unit {unit} outside 1-247 (0 is broadcast)"
        )));
    }
    Ok(unit)
}

pub fn network_frame(spec: &str) -> Result<Vec<u8>, CliError> {
    let frame = hex::decode(spec).map_err(CliError::BadHex)?;
    if frame.len() < HEADER_LEN {
        return Err(CliError::Usage(format!(
            "raw frame must include a {HEADER_LEN} byte mbap header, got {} bytes",
            frame.len()
        )));
    }
    let length = u16::from_be_bytes([frame[4], frame[5]]);
    if length < 2 || length as usize != frame.len() - HEADER_LEN + 1 {
        return Err(CliError::Usage(format!(
            "raw mbap length field {length} does not match the frame body"
        )));
    }
    if length > MAX_LENGTH {
        return Err(CliError::Usage(format!(
            "raw mbap length field {length} exceeds {MAX_LENGTH}"
        )));
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_parse_ranges_and_lists() {
        let expected: Vec<u8> = (1..=16).collect();
        assert_eq!(parse_units("1-16"), Ok(expected));
        assert_eq!(parse_units("5,1-3,7"), Ok(vec![1, 2, 3, 5, 7]));
        assert_eq!(
            parse_units("9-7"),
            Err(CliError::BadUnits("descending range 9-7".to_string()))
        );
        assert_eq!(
            parse_units("0"),
            Err(CliError::BadUnits(
                "unit 0 outside 1-247 (0 is broadcast)".to_string()
            ))
        );
        assert_eq!(
            parse_units("300"),
            Err(CliError::BadUnits(
                "cannot parse unit \"300\" as a number 0-255".to_string()
            ))
        );
        assert_eq!(parse_units("247"), Ok(vec![247]));
    }

    #[test]
    fn value_lists_parse_and_reject_garbage() {
        assert_eq!(register_list("10, 20,30"), Ok(vec![10, 20, 30]));
        assert_eq!(coil_list("1,0,1"), Ok(vec![true, false, true]));
        assert!(coil_list("2").is_err());
        assert!(register_list("1,,2").is_err());
        assert!(register_list("99999").is_err());
        assert_eq!(coil_value(0), Ok(false));
        assert_eq!(coil_value(1), Ok(true));
        assert!(coil_value(7).is_err());
    }

    #[test]
    fn network_frame_validates_mbap_shape() {
        let good = network_frame("000100000006010300000001").expect("frame");
        assert_eq!(good.len(), 12);
        assert!(network_frame("0001").is_err());
        assert!(network_frame("abc").is_err());
        assert!(network_frame("000100000009010300000001").is_err());
    }
}
