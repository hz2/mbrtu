//! Cross-validated against a batch of frames generated and independently
//! decoded with `pymodbus` (not hand-derived): varied addresses,
//! quantities, and values across all three supported function codes plus
//! exception responses. Modbus RTU field traffic isn't published as bulk
//! capture logs the way some other link-layer protocols are, so this
//! corpus is reference-implementation-generated rather than a real
//! capture; `tests/fixtures/pymodbus_reference_corpus.txt` holds one
//! `HEX|DIRECTION|KIND|...fields...` line per frame.

use mbrtu::message::{ModbusRequest, ModbusResponse};
use mbrtu::{Frame, decode_request, decode_response};

const FIXTURES: &str = include_str!("fixtures/pymodbus_reference_corpus.txt");

fn hex_decode(hex: &str) -> std::vec::Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn matches_pymodbus_on_a_generated_reference_corpus() {
    let mut checked = 0usize;

    for line in FIXTURES.lines() {
        let mut parts = line.split('|');
        let hex = parts.next().unwrap();
        let direction = parts.next().unwrap();
        let kind = parts.next().unwrap();
        let dev_id: u8 = parts.next().unwrap().parse().unwrap();

        let raw = hex_decode(hex);
        let frame = Frame::parse(&raw).unwrap_or_else(|e| panic!("failed to parse {hex}: {e}"));
        assert_eq!(frame.address(), dev_id, "address mismatch for {hex}");

        match (direction, kind) {
            ("request", "read_holding_registers") => {
                let addr: u16 = parts.next().unwrap().parse().unwrap();
                let count: u16 = parts.next().unwrap().parse().unwrap();
                let ModbusRequest::ReadHoldingRegisters(m) = decode_request(&raw).unwrap() else {
                    panic!("expected ReadHoldingRegisters request for {hex}");
                };
                assert_eq!(m.starting_address, addr, "{hex}");
                assert_eq!(m.quantity, count, "{hex}");
            }
            ("response", "read_holding_registers") => {
                let n: usize = parts.next().unwrap().parse().unwrap();
                let expected: std::vec::Vec<u16> = parts
                    .next()
                    .unwrap()
                    .split(',')
                    .map(|v| v.parse().unwrap())
                    .collect();
                let ModbusResponse::ReadHoldingRegisters(m) = decode_response(&raw).unwrap() else {
                    panic!("expected ReadHoldingRegisters response for {hex}");
                };
                assert_eq!(usize::from(m.count), n, "{hex}");
                assert_eq!(&m.registers[..n], &expected[..], "{hex}");
            }
            ("request", "write_single_register") => {
                let addr: u16 = parts.next().unwrap().parse().unwrap();
                let value: u16 = parts.next().unwrap().parse().unwrap();
                let ModbusRequest::WriteSingleRegister(m) = decode_request(&raw).unwrap() else {
                    panic!("expected WriteSingleRegister request for {hex}");
                };
                assert_eq!(m.address, addr, "{hex}");
                assert_eq!(m.value, value, "{hex}");
            }
            ("request", "read_coils") => {
                let addr: u16 = parts.next().unwrap().parse().unwrap();
                let count: u16 = parts.next().unwrap().parse().unwrap();
                let ModbusRequest::ReadCoils(m) = decode_request(&raw).unwrap() else {
                    panic!("expected ReadCoils request for {hex}");
                };
                assert_eq!(m.starting_address, addr, "{hex}");
                assert_eq!(m.quantity, count, "{hex}");
            }
            ("response", "read_coils") => {
                let byte_count: u8 = parts.next().unwrap().parse().unwrap();
                let bits = parts.next().unwrap();
                let ModbusResponse::ReadCoils(m) = decode_response(&raw).unwrap() else {
                    panic!("expected ReadCoils response for {hex}");
                };
                assert_eq!(m.byte_count, byte_count, "{hex}");
                for (i, c) in bits.chars().enumerate() {
                    assert_eq!(m.get(i), Some(c == '1'), "{hex} bit {i}");
                }
            }
            ("response", "exception") => {
                let fc: u8 = parts.next().unwrap().parse().unwrap();
                let exc_code: u8 = parts.next().unwrap().parse().unwrap();
                let ModbusResponse::Exception(m) = decode_response(&raw).unwrap() else {
                    panic!("expected Exception response for {hex}");
                };
                assert_eq!(m.function_code, fc, "{hex}");
                assert_eq!(u8::from(m.exception_code), exc_code, "{hex}");
            }
            (dir, k) => panic!("unhandled fixture kind: {dir}/{k}"),
        }

        checked += 1;
    }

    assert!(
        checked > 40,
        "expected a substantial corpus, only checked {checked}"
    );
}
