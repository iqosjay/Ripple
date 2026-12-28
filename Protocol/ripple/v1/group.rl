module group;
import common;
import user;

enum JoinPolicy {
  unspecified = 0
  open = 1
  approval = 2
};

enum GroupRole {
  unspecified = 0
  owner = 1
  member = 2
};

enum JoinState {
  unspecified = 0
  pending = 1
  accepted = 2
  rejected = 3
};

group
  group_id:int
  owner_id:int
  name:string
  avatar_file_id:bytes
  join_policy:JoinPolicy
  dissolved:Bool
  revision:long
  description:string
  pending_count:uint
  unread_count:uint
= Group;

@recode(3) group
  group_id:int
  owner_id:int
  name:string
  avatar_file_id:bytes
  join_policy:JoinPolicy
  dissolved:Bool
  revision:long
  description:string
  pending_count:varuint
  unread_count:varuint
= Group;

groupMember flags:# user:flags.0?User role:GroupRole joined_at:long = GroupMember;

joinApplication flags:#
  application_id:long
  group_id:int
  applicant:flags.0?User
  state:JoinState
  updated_at:long
= JoinApplication;

createGroupResponse flags:# group:flags.0?Group = CreateGroupResponse;

getGroupResponse flags:#
  group:flags.0?Group
  my_role:GroupRole
  // Returned only to active members that requested the image. Never in ListGroups.
  avatar_jpeg:bytes
= GetGroupResponse;

listGroupsResponse flags:#
  groups:Vector<Group>
  page:flags.0?PageInfo
  watching:Bool
  muted_group_ids:Vector<int>
= ListGroupsResponse;

// Coalescible invalidation only. Re-read ListGroups on this stream or after reconnecting.
groupListChanged = GroupListChanged;

listMembersResponse flags:# members:Vector<GroupMember> page:flags.0?PageInfo = ListMembersResponse;

updateGroupResponse flags:# group:flags.0?Group = UpdateGroupResponse;

joinGroupResponse flags:# application:flags.0?JoinApplication = JoinGroupResponse;

listJoinApplicationsResponse flags:#
  applications:Vector<JoinApplication>
  page:flags.0?PageInfo
= ListJoinApplicationsResponse;

decideJoinResponse flags:# application:flags.0?JoinApplication = DecideJoinResponse;

leaveGroupResponse = LeaveGroupResponse;

dissolveGroupResponse = DissolveGroupResponse;

groupChanged flags:# group_id:int change:flags.0?GroupChangedChange = GroupChanged;

groupChangedChange.group Group = GroupChangedChange;
groupChangedChange.application JoinApplication = GroupChangedChange;
groupChangedChange.joined GroupMember = GroupChangedChange;
groupChangedChange.departedUserId int = GroupChangedChange;

---functions---

createGroup
  operation_id:bytes
  name:string
  join_policy:JoinPolicy
  avatar_file_id:bytes
  description:string
  avatar_jpeg:bytes
= CreateGroupResponse;

getGroup group_id:int include_avatar:Bool = GetGroupResponse;

listGroups flags:# pagination:flags.0?SnapshotPage watch_changes:Bool = ListGroupsResponse;

listMembers flags:# group_id:int page:flags.0?PageRequest = ListMembersResponse;

// Only owners may modify supplied fields. Empty avatar bytes remove the image.
updateGroup flags:#
  operation_id:bytes
  group_id:int
  name:flags.0?string
  avatar_jpeg:flags.1?bytes
  join_policy:flags.2?JoinPolicy
= UpdateGroupResponse;

// An approval group only admits the applicant after an owner decision.
joinGroup operation_id:bytes group_id:int = JoinGroupResponse;

listJoinApplications flags:# group_id:int pagination:flags.0?SnapshotPage = ListJoinApplicationsResponse;

decideJoin flags:#
  operation_id:bytes
  application_id:long
  accept:flags.0?Bool
  group_id:int
= DecideJoinResponse;

leaveGroup operation_id:bytes group_id:int = LeaveGroupResponse;

dissolveGroup operation_id:bytes group_id:int = DissolveGroupResponse;
