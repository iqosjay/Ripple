module conversation;
import common;
import message;

// Private IDs pack max(a,b) in the high 32 bits and min(a,b) in the low bits. Groups use group_id.
conversation flags:#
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
dialogState flags:#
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

syncDialogsResponse flags:# dialogs:Vector<DialogState> more:flags.0?true conflict:flags.1?true = SyncDialogsResponse;

---functions---

listConversations flags:# pagination:flags.0?SnapshotPage = ListConversationsResponse;

setMute flags:# operation_id:bytes conversation_id:long muted:flags.0?Bool = SetMuteResponse;

// Without a patch, return changes in ascending account revision. With a patch,
// return that conversation only. A stale base never overwrites a newer edit.
syncDialogs flags:# after_revision:long patch:flags.0?DialogPatch = SyncDialogsResponse;
