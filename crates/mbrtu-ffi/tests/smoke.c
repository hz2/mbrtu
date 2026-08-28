/* Minimal C smoke test for the mbrtu C FFI: links against libmbrtu_ffi
 * and exercises the header end to end against reference frames
 * (cross-checked against pymodbus, the same fixtures verified in mbrtu's
 * own tests). */

#include <stdio.h>
#include <string.h>

#include "mbrtu.h"

static int failures = 0;

#define CHECK(cond)                                                          \
  do {                                                                       \
    if (!(cond)) {                                                           \
      fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);        \
      failures++;                                                            \
    }                                                                        \
  } while (0)

int main(void) {
  printf("mbrtu version: %s\n", mbrtu_version());

  /* Read Holding Registers request: unit 0x11, starting address 0x006B,
   * quantity 3. */
  uint8_t rhr_req_frame[] = {0x11, 0x03, 0x00, 0x6B, 0x00, 0x03, 0x76, 0x87};
  MbrtuFfiError err = MBRTU_FFI_ERROR_OK;
  MbrtuFfiRequest *rhr_req =
      mbrtu_decode_request(rhr_req_frame, sizeof(rhr_req_frame), &err);
  CHECK(rhr_req != NULL);
  CHECK(err == MBRTU_FFI_ERROR_OK);
  CHECK(mbrtu_request_address(rhr_req) == 0x11);
  CHECK(mbrtu_request_function_code(rhr_req) == 0x03);

  MbrtuReadHoldingRegistersRequest rhr_req_out;
  CHECK(mbrtu_request_as_read_holding_registers(rhr_req, &rhr_req_out));
  CHECK(rhr_req_out.starting_address == 0x006B);
  CHECK(rhr_req_out.quantity == 3);

  /* a non-matching accessor must fail cleanly on this handle */
  MbrtuReadCoilsRequest wrong_req;
  CHECK(!mbrtu_request_as_read_coils(rhr_req, &wrong_req));

  mbrtu_request_free(rhr_req);

  /* Read Holding Registers response: registers 0x022B, 0x0000, 0x0064. */
  uint8_t rhr_resp_frame[] = {0x11, 0x03, 0x06, 0x02, 0x2B, 0x00,
                               0x00, 0x00, 0x64, 0xC8, 0xBA};
  MbrtuFfiResponse *rhr_resp =
      mbrtu_decode_response(rhr_resp_frame, sizeof(rhr_resp_frame), &err);
  CHECK(rhr_resp != NULL);
  CHECK(mbrtu_response_function_code(rhr_resp) == 0x03);

  MbrtuReadHoldingRegistersResponse rhr_resp_out;
  CHECK(mbrtu_response_as_read_holding_registers(rhr_resp, &rhr_resp_out));
  CHECK(rhr_resp_out.count == 3);
  CHECK(rhr_resp_out.registers[0] == 0x022B);
  CHECK(rhr_resp_out.registers[1] == 0x0000);
  CHECK(rhr_resp_out.registers[2] == 0x0064);

  mbrtu_response_free(rhr_resp);

  /* Write Single Register request/response (identical shape): address 1,
   * value 3. */
  uint8_t wsr_frame[] = {0x01, 0x06, 0x00, 0x01, 0x00, 0x03, 0x98, 0x0B};
  MbrtuFfiRequest *wsr_req =
      mbrtu_decode_request(wsr_frame, sizeof(wsr_frame), &err);
  CHECK(wsr_req != NULL);
  MbrtuWriteSingleRegister wsr_out;
  CHECK(mbrtu_request_as_write_single_register(wsr_req, &wsr_out));
  CHECK(wsr_out.address == 1);
  CHECK(wsr_out.value == 3);
  mbrtu_request_free(wsr_req);

  /* Read Coils response: byte_count=5, bits 0xCD 0x6B 0x05 0x01 0x00 (LSB
   * of the first byte is the first coil). */
  uint8_t coils_frame[] = {0x11, 0x01, 0x05, 0xCD, 0x6B,
                            0x05, 0x01, 0x00, 0xB0, 0x3B};
  MbrtuFfiResponse *coils_resp =
      mbrtu_decode_response(coils_frame, sizeof(coils_frame), &err);
  CHECK(coils_resp != NULL);
  MbrtuReadCoilsResponse coils_out;
  CHECK(mbrtu_response_as_read_coils(coils_resp, &coils_out));
  CHECK(coils_out.byte_count == 5);
  CHECK(coils_out.bits[0] == 0xCD);
  CHECK(coils_out.bits[3] == 0x01);
  mbrtu_response_free(coils_resp);

  /* Exception response: function 0x03 failed (0x83), Illegal Data
   * Address (0x02). */
  uint8_t exc_frame[] = {0x11, 0x83, 0x02, 0xC1, 0x34};
  MbrtuFfiResponse *exc_resp =
      mbrtu_decode_response(exc_frame, sizeof(exc_frame), &err);
  CHECK(exc_resp != NULL);
  CHECK(mbrtu_response_function_code(exc_resp) == 0x83);
  MbrtuExceptionResponse exc_out;
  CHECK(mbrtu_response_as_exception(exc_resp, &exc_out));
  CHECK(exc_out.function_code == 0x03);
  CHECK(exc_out.exception_code == 0x02);
  /* a non-matching accessor must fail cleanly on this handle */
  MbrtuReadHoldingRegistersResponse wrong_resp;
  CHECK(!mbrtu_response_as_read_holding_registers(exc_resp, &wrong_resp));
  mbrtu_response_free(exc_resp);

  /* a frame with the broadcast address (0) is valid as a request but
   * must be rejected as a response - Modbus RTU never sends a response
   * to a broadcast request. */
  uint8_t broadcast_frame[] = {0x00, 0x06, 0x00, 0x01, 0x00, 0x03, 0x99, 0xda};
  MbrtuFfiRequest *broadcast_req =
      mbrtu_decode_request(broadcast_frame, sizeof(broadcast_frame), &err);
  CHECK(broadcast_req != NULL);
  CHECK(mbrtu_request_address(broadcast_req) == 0);
  mbrtu_request_free(broadcast_req);

  MbrtuFfiError broadcast_err = MBRTU_FFI_ERROR_OK;
  CHECK(mbrtu_decode_response(broadcast_frame, sizeof(broadcast_frame),
                               &broadcast_err) == NULL);
  CHECK(broadcast_err == MBRTU_FFI_ERROR_FRAME);

  /* NULL handling: decode errors must not crash, and accessors on NULL
   * must return their documented defaults rather than dereferencing
   * anything. */
  MbrtuFfiError bad_err = MBRTU_FFI_ERROR_OK;
  uint8_t garbage[] = {0x00, 0x01, 0x02};
  CHECK(mbrtu_decode_request(garbage, sizeof(garbage), &bad_err) == NULL);
  CHECK(bad_err == MBRTU_FFI_ERROR_FRAME);

  CHECK(mbrtu_decode_request(NULL, 0, &bad_err) == NULL);
  CHECK(bad_err == MBRTU_FFI_ERROR_NULL_INPUT);

  CHECK(mbrtu_request_address(NULL) == 0);
  CHECK(mbrtu_request_function_code(NULL) == 0xFF);
  CHECK(mbrtu_response_address(NULL) == 0);
  CHECK(mbrtu_response_function_code(NULL) == 0xFF);
  CHECK(!mbrtu_request_as_read_holding_registers(NULL, &rhr_req_out));
  CHECK(!mbrtu_response_as_read_holding_registers(NULL, &rhr_resp_out));

  mbrtu_request_free(NULL);   /* must be a safe no-op */
  mbrtu_response_free(NULL);  /* must be a safe no-op */

  if (failures == 0) {
    printf("all checks passed\n");
    return 0;
  }
  fprintf(stderr, "%d check(s) failed\n", failures);
  return 1;
}
