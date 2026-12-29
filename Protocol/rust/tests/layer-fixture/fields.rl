layer 6;

fileInfo size:long @since(2) label:string = FileInfo;
user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string @since(2) badge:flags.1?string = User;
updateProfileResponse flags:# profile:flags.0?User = UpdateProfileResponse;

counted flags:# count:uint @since(2) note:flags.0?string = Counted;
@recode(3) counted flags:# count:varuint note:flags.0?string = Counted;
marker flags:# @since(2) enabled:flags.31?true @since(2) checked:flags.0?Bool
  @since(6) icon:flags.1?string = Marker;

item.empty = Item;
item.user user:User @since(2) title:string = Item;
@since(3) item.extra value:long = Item;
failure code:int = Failure;
fault Failure;

---functions---
updateProfile flags:# operation_id:bytes nickname:flags.0?string
  avatar_file_id:flags.1?bytes bio:flags.2?string gender:flags.3?string = UpdateProfileResponse;
fetch flags:# id:int @since(2) include:flags.0?true = Item;
@since(3) inspect = Counted;
