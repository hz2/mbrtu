#![no_main]
// first byte is the function code; skips the crc so the decoders see every input
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some((&fc, rest)) = data.split_first() {
        let _ = mbrtu::ModbusRequest::decode(fc, rest);
        let _ = mbrtu::ModbusResponse::decode(fc, rest);
    }
});
