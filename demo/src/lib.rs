//! Browser demo for mbrtu. The page writes its input into the input buffer,
//! calls [`decode`], and reads the result text back out of the output buffer.
//! No wasm-bindgen: three exports and a few lines of JavaScript.

use std::cell::RefCell;

const INPUT_CAP: usize = 4096;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = RefCell::new(vec![0; INPUT_CAP]);
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Returns the address of the input buffer the page writes into.
#[unsafe(no_mangle)]
pub extern "C" fn input_ptr() -> *mut u8 {
    INPUT.with(|b| b.borrow_mut().as_mut_ptr())
}

/// Decodes the first `len` bytes of the input buffer and returns the length
/// of the result text, which [`output_ptr`] points at.
#[unsafe(no_mangle)]
pub extern "C" fn decode(len: usize) -> usize {
    let text = INPUT.with(|b| {
        let b = b.borrow();
        let s = core::str::from_utf8(&b[..len.min(INPUT_CAP)]).unwrap_or("");
        render(s.trim())
    });
    OUTPUT.with(|o| {
        *o.borrow_mut() = text;
        o.borrow().len()
    })
}

/// Returns the address of the last result text.
#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    OUTPUT.with(|o| o.borrow().as_ptr())
}

fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let digits: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() % 2 != 0 {
        return Err(format!("odd number of hex digits ({})", digits.len()));
    }
    (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| format!("not hex at {i}")))
        .collect()
}

fn render(input: &str) -> String {
    let bytes = match parse_hex(input) {
        Ok(b) => b,
        Err(e) => return format!("input error: {e}"),
    };
    let slave = bytes
        .first()
        .map_or(String::new(), |a| format!("device {a}: "));
    let request = match mbrtu::decode_request(&bytes) {
        Ok(m) => format!(
            "{slave}{}\n--- decoded fields ---\n{m:#?}",
            request_summary(&m)
        ),
        Err(e) => format!("error: {e}"),
    };
    let response = match mbrtu::decode_response(&bytes) {
        Ok(m) => format!(
            "{slave}{}\n--- decoded fields ---\n{}",
            response_summary(&m),
            response_fields(&m)
        ),
        Err(e) => format!("error: {e}"),
    };
    format!("as a request:\n{request}\n\nas a response:\n{response}")
}

// one plain-language line per message
fn request_summary(m: &mbrtu::ModbusRequest) -> String {
    use mbrtu::ModbusRequest as R;
    match m {
        R::ReadHoldingRegisters(r) => format!(
            "read {} holding registers starting at {}",
            r.quantity, r.starting_address
        ),
        R::ReadCoils(r) => format!(
            "read {} coils starting at {}",
            r.quantity, r.starting_address
        ),
        R::WriteSingleRegister(w) => format!("write {} to register {}", w.value, w.address),
        other => format!(
            "{}",
            format!("{other:?}").split('(').next().unwrap_or_default()
        ),
    }
}

fn response_summary(m: &mbrtu::ModbusResponse) -> String {
    use mbrtu::ModbusResponse as R;
    match m {
        R::ReadHoldingRegisters(r) => {
            let regs = &r.registers[..usize::from(r.count).min(r.registers.len())];
            format!("{} register values: {regs:?}", regs.len())
        }
        R::ReadCoils(r) => {
            let bytes = &r.bits[..usize::from(r.byte_count).min(r.bits.len())];
            let bits: String = bytes
                .iter()
                .flat_map(|b| (0..8).map(move |i| if b >> i & 1 == 1 { '1' } else { '0' }))
                .collect();
            format!("{} coil bytes, coil 0 first: {bits}", bytes.len())
        }
        R::WriteSingleRegister(w) => {
            format!("confirmed write of {} to register {}", w.value, w.address)
        }
        R::Exception(e) => format!(
            "exception for function {}: {:?}",
            e.function_code, e.exception_code
        ),
        other => format!(
            "{}",
            format!("{other:?}").split('(').next().unwrap_or_default()
        ),
    }
}

// the fixed-size backing arrays are trimmed to the declared length
fn response_fields(m: &mbrtu::ModbusResponse) -> String {
    use mbrtu::ModbusResponse as R;
    match m {
        R::ReadHoldingRegisters(r) => format!(
            "count: {}\nregisters: {:?}",
            r.count,
            &r.registers[..usize::from(r.count).min(r.registers.len())]
        ),
        R::ReadCoils(r) => format!(
            "byte_count: {}\nbits: {:?}",
            r.byte_count,
            &r.bits[..usize::from(r.byte_count).min(r.bits.len())]
        ),
        other => format!("{other:#?}"),
    }
}
