layer 6;

fileInfo size:long = FileInfo;
@since(2) fileInfo size:long label:string = FileInfo;
user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string = User;
@since(2) user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string badge:flags.1?string = User;
updateProfileResponse flags:# profile:flags.0?User = UpdateProfileResponse;

counted count:uint = Counted;
@since(2) counted flags:# count:uint note:flags.0?string = Counted;
@recode(3) counted flags:# count:varuint note:flags.0?string = Counted;
marker = Marker;
@since(2) marker flags:# enabled:flags.31?true checked:flags.0?Bool = Marker;
@since(6) marker flags:# enabled:flags.31?true checked:flags.0?Bool icon:flags.1?string = Marker;

item.empty = Item;
item.user user:User = Item;
@since(2) item.user user:User title:string = Item;
@since(3) item.extra value:long = Item;
failure code:int = Failure;
fault Failure;

---functions---
updateProfile flags:# operation_id:bytes nickname:flags.0?string
  avatar_file_id:flags.1?bytes bio:flags.2?string gender:flags.3?string = UpdateProfileResponse;
fetch id:int = Item;
@since(2) fetch flags:# id:int include:flags.0?true = Item;
@since(3) inspect = Counted;
