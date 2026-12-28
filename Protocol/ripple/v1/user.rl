module user;
import common;
import transfer;

// Public profiles never expose the sign-in email.
user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long avatar:flags.0?FileInfo = User;

// Layer 2 adds a public bio. Older readers still receive the base constructor.
@since(2) user flags:#
  user_id:int
  nickname:string
  avatar_file_id:bytes
  revision:long
  // Describes the current avatar so clients can verify size, type and digest before display.
  avatar:flags.0?FileInfo
  // Empty means unset. Fallback text is local to the client.
  bio:string
= User;

account flags:# profile:flags.0?User email:string = Account;

getProfileResponse flags:# account:flags.0?Account = GetProfileResponse;

updateProfileResponse flags:# profile:flags.0?User = UpdateProfileResponse;

findUserRequestQuery.userId int = FindUserRequestQuery;
findUserRequestQuery.email string = FindUserRequestQuery;

findUserResponse flags:# user:flags.0?User = FindUserResponse;

profileChanged flags:# user:flags.0?User = ProfileChanged;

device device_id:bytes platform:Platform = Device;

---functions---

getProfile = GetProfileResponse;

updateProfile flags:#
  operation_id:bytes
  nickname:flags.0?string
  avatar_file_id:flags.1?bytes
= UpdateProfileResponse;

@since(2) updateProfile flags:#
  operation_id:bytes
  nickname:flags.0?string
  avatar_file_id:flags.1?bytes
  bio:flags.2?string
= UpdateProfileResponse;

// Scans and manual input share the same authenticated exact lookup and rate limit.
findUser flags:# query:flags.0?FindUserRequestQuery = FindUserResponse;
