module error;

// Zero is unspecified. Successful responses carry their typed result.
enum ErrorCode {
  unspecified = 0
  invalid_argument = 1
  unsupported_version = 2
  unsupported_method = 3
  protocol = 4
  rate_limited = 5
  unavailable = 6
  internal = 7
  unauthenticated = 100
  invalid_code = 101
  session_replaced = 102
  permission_denied = 103
  not_found = 104
  conflict = 105
  not_contact = 200
  not_member = 201
  group_dissolved = 202
  already_decided = 203
  idempotency_mismatch = 300
  cursor_expired = 301
  chunk_offset = 400
  digest_mismatch = 401
  file_too_large = 402
  call_busy = 500
  call_ended = 501
  peer_offline = 502
};

error
  code:ErrorCode
  retryable:Bool
  retry_after_ms:uint
  // Opaque diagnostic identifier. Never include secrets, message content or SQL.
  trace_id:bytes
= Error;
