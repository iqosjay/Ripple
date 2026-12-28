module auth;
import user;

helloResponse
  layer:uint
  server_time:long
  max_frame_bytes:uint
  heartbeat_interval_ms:uint
  // Legacy account-stream receipt and deletion events. Email accounts use inbox hints and explicit per-message RPCs.
  supports_message_events:Bool
  supports_profiles:Bool
  supports_group_profiles:Bool
= HelloResponse;

@recode(3) helloResponse flags:#
  layer:uint
  server_time:long
  max_frame_bytes:uint
  heartbeat_interval_ms:uint
  supports_message_events:flags.0?true
  supports_profiles:flags.1?true
  supports_group_profiles:flags.2?true
= HelloResponse;

registrationCodeResponse challenge_id:bytes expires_at:long resend_after_ms:uint = RegistrationCodeResponse;

session flags:#
  session_id:bytes
  access_token:bytes
  refresh_token:bytes
  access_expires_at:long
  refresh_expires_at:long
  account:flags.0?Account
= Session;

// Registration never authenticates the connection.
registerResponse = RegisterResponse;

passwordLoginResponse flags:# session:flags.0?Session = PasswordLoginResponse;

resumeSessionResponse flags:# account:flags.0?Account session_id:bytes = ResumeSessionResponse;

refreshSessionResponse flags:# session:flags.0?Session = RefreshSessionResponse;

logoutResponse = LogoutResponse;

// Match the current session_id and let the silent refresh determine whether sign-in is required.
sessionRevoked session_id:bytes replaced:Bool = SessionRevoked;

---functions---

hello flags:# device:flags.0?Device client_version:string supports_message_events:Bool = HelloResponse;

registrationCode operation_id:bytes email:string = RegistrationCodeResponse;

// Bind the first password to an email verified by this registration challenge.
register operation_id:bytes challenge_id:bytes code:string email:string password:bytes = RegisterResponse;

passwordLogin email:string password:bytes = PasswordLoginResponse;

// Show cached dialogs immediately. Only an explicit credential rejection triggers refresh.
resumeSession access_token:bytes = ResumeSessionResponse;

// Reuse operation_id across retries. Transient failures preserve the account and main screen.
refreshSession operation_id:bytes refresh_token:bytes = RefreshSessionResponse;

logout = LogoutResponse;
