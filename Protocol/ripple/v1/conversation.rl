module conversation;
import common;
import message;

// Private IDs pack max(a,b) in the high 32 bits and min(a,b) in the low bits. Groups use group_id.
conversation flags:#
  conversation_id:long
  type:ConversationType
  peer:flags.0?ConversationPeer
  muted:Bool
  // Reads can skip messages, so the difference between two IDs is not an unread count.
  unread_count:ulong
  last_visible_message_id:long
  updated_at:long
  // Last private message, receipt or deletion event visible to this viewer.
  revision:long
  last_message:flags.1?ChatMessage
= Conversation;

@recode(3) conversation flags:#
  conversation_id:long
  type:ConversationType
  peer:flags.0?ConversationPeer
  muted:flags.2?true
  unread_count:varulong
  last_visible_message_id:long
  updated_at:long
  revision:long
  last_message:flags.1?ChatMessage
= Conversation;

conversationPeer.userId int = ConversationPeer;
conversationPeer.groupId int = ConversationPeer;

listConversationsResponse flags:#
  conversations:Vector<Conversation>
  page:flags.0?PageInfo
= ListConversationsResponse;

setMuteResponse flags:# conversation:flags.0?Conversation = SetMuteResponse;

conversationChanged flags:# conversation:flags.0?Conversation = ConversationChanged;

// Author-only state. This is never part of a peer's Conversation or message stream.
dialogState
  conversation_id:long
  revision:long
  draft:string
  pinned:Bool
  muted:Bool
  archived:Bool
  // -1 means visible. A higher message ID brings a dismissed dialog back.
  hidden_through:long
= DialogState;

@recode(3) dialogState flags:#
  conversation_id:long
  revision:long
  draft:string
  pinned:flags.0?true
  muted:flags.1?true
  archived:flags.2?true
  hidden_through:long
= DialogState;

// Unlike state bits, absent and explicit false have distinct meanings in a patch.
dialogPatch flags:#
  conversation_id:long
  expected_revision:long
  draft:flags.0?string
  pinned:flags.1?Bool
  muted:flags.2?Bool
  archived:flags.3?Bool
  hidden_through:flags.4?long
= DialogPatch;

syncDialogsResponse dialogs:Vector<DialogState> more:Bool conflict:Bool = SyncDialogsResponse;
@recode(3) syncDialogsResponse flags:# dialogs:Vector<DialogState> more:flags.0?true conflict:flags.1?true = SyncDialogsResponse;

---functions---

listConversations flags:# pagination:flags.0?SnapshotPage = ListConversationsResponse;

setMute flags:# operation_id:bytes conversation_id:long muted:flags.0?Bool = SetMuteResponse;

// Without a patch, return changes in ascending account revision. With a patch,
// return that conversation only. A stale base never overwrites a newer edit.
syncDialogs flags:# after_revision:long patch:flags.0?DialogPatch = SyncDialogsResponse;
