//! C FFI bindings for the `mbrtu` Modbus RTU decoder.
//!
//! Exposes a decode-only subset of `mbrtu`'s API: decode a single frame
//! from a raw byte buffer into an opaque handle, then read its fields via
//! an `mbrtu_request_as_<type>`/`mbrtu_response_as_<type>` function that
//! fills a plain C struct. Request and response decoding are separate
//! entry points because Modbus can't tell the two apart from the bytes
//! alone (see `mbrtu`'s own `message` module docs) - the caller must
//! already know which one it's looking at. See `include/mbrtu.h` for the
//! generated C declarations.
//!
//! This crate is a plain (non-`no_std`) library: it targets host
//! environments linking a shared or static C library, not the embedded
//! `no_alloc` use case `mbrtu` itself supports. Embedded consumers should
//! use the `mbrtu` Rust crate directly.

use std::ffi::c_char;
use std::ptr;

use mbrtu::message::{
    ExceptionResponse, ReadCoilsRequest, ReadCoilsResponse, ReadHoldingRegistersRequest,
    ReadHoldingRegistersResponse, WriteSingleRegister,
};
use mbrtu::{ModbusRequest, ModbusResponse};

/// Largest number of registers a single Read Holding Registers response
/// can carry, per the Modbus spec.
pub const MBRTU_FFI_MAX_REGISTERS: usize = 125;
/// Bytes needed to hold the largest possible Read Coils response's packed
/// bits, per the Modbus spec (2000 coils / 8 bits per byte).
pub const MBRTU_FFI_MAX_COIL_BYTES: usize = 250;

/// Opaque handle to a decoded Modbus RTU request, owned by the caller
/// until freed with [`mbrtu_request_free`].
pub struct MbrtuFfiRequest {
    address: u8,
    request: ModbusRequest,
}

/// Opaque handle to a decoded Modbus RTU response, owned by the caller
/// until freed with [`mbrtu_response_free`].
pub struct MbrtuFfiResponse {
    address: u8,
    response: ModbusResponse,
}

/// Error codes returned by [`mbrtu_decode_request`]/[`mbrtu_decode_response`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MbrtuFfiError {
    /// No error.
    Ok = 0,
    /// The `buf` pointer was NULL.
    NullInput = 1,
    /// The frame itself was malformed (too short, bad CRC-16).
    Frame = 2,
    /// The function code is unknown/undecoded for the requested
    /// direction, or the data was malformed for that function code.
    Message = 3,
}

impl From<mbrtu::MbrtuError> for MbrtuFfiError {
    fn from(e: mbrtu::MbrtuError) -> Self {
        match e {
            mbrtu::MbrtuError::Frame(_) => Self::Frame,
            // covers Message(_) and any future non_exhaustive variant
            _ => Self::Message,
        }
    }
}

fn set_error(out_error: *mut MbrtuFfiError, code: MbrtuFfiError) {
    if !out_error.is_null() {
        // SAFETY: caller guarantees `out_error` is a valid write target or NULL.
        unsafe {
            out_error.write(code);
        }
    }
}

/// Decodes a single Modbus RTU frame from `buf` (`len` bytes long) as a
/// request. `buf` must contain exactly one frame - Modbus RTU has no
/// length field of its own, so there's no trailing-bytes case to skip
/// past the way a preamble-based protocol's decoder would.
///
/// On success, returns a non-NULL handle (free it with
/// [`mbrtu_request_free`] when done) and, if `out_error` is non-NULL,
/// writes [`MbrtuFfiError::Ok`] through it. On failure, returns NULL and,
/// if `out_error` is non-NULL, writes the reason through it.
///
/// # Safety
/// `buf` must be NULL or valid for reads of `len` bytes. `out_error` must
/// be NULL or a pointer valid for a single write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_decode_request(
    buf: *const u8,
    len: usize,
    out_error: *mut MbrtuFfiError,
) -> *mut MbrtuFfiRequest {
    if buf.is_null() {
        set_error(out_error, MbrtuFfiError::NullInput);
        return ptr::null_mut();
    }
    // SAFETY: caller guarantees `buf` is valid for reads of `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };

    let frame = match mbrtu::Frame::parse(bytes) {
        Ok(frame) => frame,
        Err(e) => {
            set_error(out_error, MbrtuFfiError::from(mbrtu::MbrtuError::from(e)));
            return ptr::null_mut();
        }
    };
    match ModbusRequest::decode(frame.function_code(), frame.data()) {
        Ok(request) => {
            set_error(out_error, MbrtuFfiError::Ok);
            Box::into_raw(Box::new(MbrtuFfiRequest {
                address: frame.address(),
                request,
            }))
        }
        Err(e) => {
            set_error(out_error, MbrtuFfiError::from(mbrtu::MbrtuError::from(e)));
            ptr::null_mut()
        }
    }
}

/// Decodes a single Modbus RTU frame from `buf` (`len` bytes long) as a
/// response. See [`mbrtu_decode_request`] for the framing/error contract,
/// which is otherwise identical - except that a frame with the broadcast
/// address (`0`) is rejected with [`MbrtuFfiError::Frame`], since Modbus
/// RTU never sends a response to a broadcast request.
///
/// # Safety
/// `buf` must be NULL or valid for reads of `len` bytes. `out_error` must
/// be NULL or a pointer valid for a single write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_decode_response(
    buf: *const u8,
    len: usize,
    out_error: *mut MbrtuFfiError,
) -> *mut MbrtuFfiResponse {
    if buf.is_null() {
        set_error(out_error, MbrtuFfiError::NullInput);
        return ptr::null_mut();
    }
    // SAFETY: caller guarantees `buf` is valid for reads of `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buf, len) };

    let frame = match mbrtu::Frame::parse_response(bytes) {
        Ok(frame) => frame,
        Err(e) => {
            set_error(out_error, MbrtuFfiError::from(mbrtu::MbrtuError::from(e)));
            return ptr::null_mut();
        }
    };
    match ModbusResponse::decode(frame.function_code(), frame.data()) {
        Ok(response) => {
            set_error(out_error, MbrtuFfiError::Ok);
            Box::into_raw(Box::new(MbrtuFfiResponse {
                address: frame.address(),
                response,
            }))
        }
        Err(e) => {
            set_error(out_error, MbrtuFfiError::from(mbrtu::MbrtuError::from(e)));
            ptr::null_mut()
        }
    }
}

/// Frees a handle returned by [`mbrtu_decode_request`]. Passing NULL is a
/// no-op.
///
/// # Safety
/// `req` must be NULL or a pointer previously returned by
/// [`mbrtu_decode_request`] that has not already been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_free(req: *mut MbrtuFfiRequest) {
    if !req.is_null() {
        // SAFETY: caller guarantees `req` is a live handle from `mbrtu_decode_request`.
        drop(unsafe { Box::from_raw(req) });
    }
}

/// Frees a handle returned by [`mbrtu_decode_response`]. Passing NULL is
/// a no-op.
///
/// # Safety
/// `resp` must be NULL or a pointer previously returned by
/// [`mbrtu_decode_response`] that has not already been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_free(resp: *mut MbrtuFfiResponse) {
    if !resp.is_null() {
        // SAFETY: caller guarantees `resp` is a live handle from `mbrtu_decode_response`.
        drop(unsafe { Box::from_raw(resp) });
    }
}

/// The request's unit/slave address, or `0` for a NULL handle.
///
/// # Safety
/// `req` must be NULL or a valid, non-freed handle from [`mbrtu_decode_request`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_address(req: *const MbrtuFfiRequest) -> u8 {
    // SAFETY: caller guarantees `req` is a valid handle or NULL.
    unsafe { req.as_ref() }.map_or(0, |r| r.address)
}

/// The request's function code, or `0xFF` for a NULL handle.
///
/// # Safety
/// `req` must be NULL or a valid, non-freed handle from [`mbrtu_decode_request`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_function_code(req: *const MbrtuFfiRequest) -> u8 {
    // SAFETY: caller guarantees `req` is a valid handle or NULL.
    unsafe { req.as_ref() }.map_or(0xFF, |r| r.request.function_code())
}

/// The response's unit/slave address, or `0` for a NULL handle.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_address(resp: *const MbrtuFfiResponse) -> u8 {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    unsafe { resp.as_ref() }.map_or(0, |r| r.address)
}

/// The response's function code (with the high bit set for an exception
/// response), or `0xFF` for a NULL handle.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_function_code(resp: *const MbrtuFfiResponse) -> u8 {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    unsafe { resp.as_ref() }.map_or(0xFF, |r| r.response.function_code())
}

/// Read Holding Registers (function code 3) request: which registers to
/// read.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuReadHoldingRegistersRequest {
    /// Address of the first register to read.
    pub starting_address: u16,
    /// Number of registers to read.
    pub quantity: u16,
}

impl From<ReadHoldingRegistersRequest> for MbrtuReadHoldingRegistersRequest {
    fn from(m: ReadHoldingRegistersRequest) -> Self {
        Self {
            starting_address: m.starting_address,
            quantity: m.quantity,
        }
    }
}

/// Read Holding Registers (function code 3) response: the register
/// values read. `registers[..count]` are meaningful; the rest are unused
/// padding.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuReadHoldingRegistersResponse {
    /// Number of valid entries in `registers`.
    pub count: u8,
    /// Register values, indexed in request order.
    pub registers: [u16; MBRTU_FFI_MAX_REGISTERS],
}

impl From<ReadHoldingRegistersResponse> for MbrtuReadHoldingRegistersResponse {
    fn from(m: ReadHoldingRegistersResponse) -> Self {
        Self {
            count: m.count,
            registers: m.registers,
        }
    }
}

/// Read Coils (function code 1) request: which coils to read.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuReadCoilsRequest {
    /// Address of the first coil to read.
    pub starting_address: u16,
    /// Number of coils to read.
    pub quantity: u16,
}

impl From<ReadCoilsRequest> for MbrtuReadCoilsRequest {
    fn from(m: ReadCoilsRequest) -> Self {
        Self {
            starting_address: m.starting_address,
            quantity: m.quantity,
        }
    }
}

/// Read Coils (function code 1) response: the coil values read, packed
/// one bit per coil (LSB of `bits[0]` is the first requested coil).
/// `bits[..byte_count]` are meaningful.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuReadCoilsResponse {
    /// Number of valid bytes in `bits`.
    pub byte_count: u8,
    /// Packed coil bits.
    pub bits: [u8; MBRTU_FFI_MAX_COIL_BYTES],
}

impl From<ReadCoilsResponse> for MbrtuReadCoilsResponse {
    fn from(m: ReadCoilsResponse) -> Self {
        Self {
            byte_count: m.byte_count,
            bits: m.bits,
        }
    }
}

/// Write Single Register (function code 6) request or response - the two
/// share an identical wire shape (the response echoes the confirmed
/// address and value).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuWriteSingleRegister {
    /// Address of the register written.
    pub address: u16,
    /// Value written.
    pub value: u16,
}

impl From<WriteSingleRegister> for MbrtuWriteSingleRegister {
    fn from(m: WriteSingleRegister) -> Self {
        Self {
            address: m.address,
            value: m.value,
        }
    }
}

/// An exception response: the function code that failed (high bit
/// already cleared) and why.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MbrtuExceptionResponse {
    /// The function code that failed (e.g. `0x03`, not `0x83`).
    pub function_code: u8,
    /// Raw exception code (see the Modbus Application Protocol
    /// specification, section 7, for the standard meanings).
    pub exception_code: u8,
}

impl From<ExceptionResponse> for MbrtuExceptionResponse {
    fn from(m: ExceptionResponse) -> Self {
        Self {
            function_code: m.function_code,
            exception_code: m.exception_code.into(),
        }
    }
}

/// Reads `req`'s request as Read Holding Registers into `out`, returning
/// `true` on a match. Returns `false` without writing to `out` if `req`
/// is NULL or holds a different function code.
///
/// # Safety
/// `req` must be NULL or a valid, non-freed handle from [`mbrtu_decode_request`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_as_read_holding_registers(
    req: *const MbrtuFfiRequest,
    out: *mut MbrtuReadHoldingRegistersRequest,
) -> bool {
    // SAFETY: caller guarantees `req` is a valid handle or NULL.
    let Some(r) = (unsafe { req.as_ref() }) else {
        return false;
    };
    let ModbusRequest::ReadHoldingRegisters(inner) = r.request else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `req`'s request as Read Coils into `out`, returning `true` on a
/// match. Returns `false` without writing to `out` if `req` is NULL or
/// holds a different function code.
///
/// # Safety
/// `req` must be NULL or a valid, non-freed handle from [`mbrtu_decode_request`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_as_read_coils(
    req: *const MbrtuFfiRequest,
    out: *mut MbrtuReadCoilsRequest,
) -> bool {
    // SAFETY: caller guarantees `req` is a valid handle or NULL.
    let Some(r) = (unsafe { req.as_ref() }) else {
        return false;
    };
    let ModbusRequest::ReadCoils(inner) = r.request else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `req`'s request as Write Single Register into `out`, returning
/// `true` on a match. Returns `false` without writing to `out` if `req`
/// is NULL or holds a different function code.
///
/// # Safety
/// `req` must be NULL or a valid, non-freed handle from [`mbrtu_decode_request`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_request_as_write_single_register(
    req: *const MbrtuFfiRequest,
    out: *mut MbrtuWriteSingleRegister,
) -> bool {
    // SAFETY: caller guarantees `req` is a valid handle or NULL.
    let Some(r) = (unsafe { req.as_ref() }) else {
        return false;
    };
    let ModbusRequest::WriteSingleRegister(inner) = r.request else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `resp`'s response as Read Holding Registers into `out`,
/// returning `true` on a match. Returns `false` without writing to `out`
/// if `resp` is NULL or holds a different function code.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_as_read_holding_registers(
    resp: *const MbrtuFfiResponse,
    out: *mut MbrtuReadHoldingRegistersResponse,
) -> bool {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    let Some(r) = (unsafe { resp.as_ref() }) else {
        return false;
    };
    let ModbusResponse::ReadHoldingRegisters(inner) = r.response else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `resp`'s response as Read Coils into `out`, returning `true` on
/// a match. Returns `false` without writing to `out` if `resp` is NULL or
/// holds a different function code.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_as_read_coils(
    resp: *const MbrtuFfiResponse,
    out: *mut MbrtuReadCoilsResponse,
) -> bool {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    let Some(r) = (unsafe { resp.as_ref() }) else {
        return false;
    };
    let ModbusResponse::ReadCoils(inner) = r.response else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `resp`'s response as Write Single Register into `out`, returning
/// `true` on a match. Returns `false` without writing to `out` if `resp`
/// is NULL or holds a different function code.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_as_write_single_register(
    resp: *const MbrtuFfiResponse,
    out: *mut MbrtuWriteSingleRegister,
) -> bool {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    let Some(r) = (unsafe { resp.as_ref() }) else {
        return false;
    };
    let ModbusResponse::WriteSingleRegister(inner) = r.response else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// Reads `resp`'s response as an exception into `out`, returning `true`
/// on a match. Returns `false` without writing to `out` if `resp` is NULL
/// or holds a normal (non-exception) response.
///
/// # Safety
/// `resp` must be NULL or a valid, non-freed handle from [`mbrtu_decode_response`].
/// `out` must be a valid write target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mbrtu_response_as_exception(
    resp: *const MbrtuFfiResponse,
    out: *mut MbrtuExceptionResponse,
) -> bool {
    // SAFETY: caller guarantees `resp` is a valid handle or NULL.
    let Some(r) = (unsafe { resp.as_ref() }) else {
        return false;
    };
    let ModbusResponse::Exception(inner) = r.response else {
        return false;
    };
    // SAFETY: caller guarantees `out` is a valid write target.
    unsafe {
        out.write(inner.into());
    }
    true
}

/// This crate's version string, as a NUL-terminated C string with static
/// lifetime.
#[unsafe(no_mangle)]
pub extern "C" fn mbrtu_version() -> *const c_char {
    const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr().cast::<c_char>()
}
