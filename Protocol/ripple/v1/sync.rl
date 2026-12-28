module sync;
import contact;
import conversation;
import group;
import message;
import receipt;
import user;

// Each device advances only through a contiguous prefix of locally committed account events.
syncEvent flags:# sync_seq:long update:flags.0?SyncEventUpdate = SyncEvent;

syncEventUpdate.message box<ChatMessage> = SyncEventUpdate;
syncEventUpdate.receipt ReceiptChanged = SyncEventUpdate;
syncEventUpdate.deleted MessagesDeleted = SyncEventUpdate;
syncEventUpdate.contact ContactChanged = SyncEventUpdate;
syncEventUpdate.group GroupChanged = SyncEventUpdate;
syncEventUpdate.conversation box<ConversationChanged> = SyncEventUpdate;
syncEventUpdate.profile ProfileChanged = SyncEventUpdate;
syncEventUpdate.suppressed Suppressed = SyncEventUpdate;

suppressed = Suppressed;

beginSnapshotResponse flags:#
  snapshot_id:bytes
  through_seq:long
  account:flags.0?Account
= BeginSnapshotResponse;

getUpdatesResponse events:Vector<SyncEvent> through_seq:long has_more:Bool = GetUpdatesResponse;

---functions---

beginSnapshot = BeginSnapshotResponse;

getUpdates after_seq:long limit:uint = GetUpdatesResponse;
@recode(3) getUpdates after_seq:long limit:varuint = GetUpdatesResponse;
