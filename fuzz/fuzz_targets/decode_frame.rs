#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = mbrtu::decode_request(data);
    let _ = mbrtu::decode_response(data);
});
