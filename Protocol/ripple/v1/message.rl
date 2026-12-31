module message;
import call;
import common;
import error;
import receipt;
import transfer;

mention
  user_id:int
  // Byte range [offset, offset + length) in the original UTF-8 text.
  offset:uint
  length:uint
= Mention;

textContent text:string mentions:Vector<Mention> = TextContent;

imageContent flags:# image:flags.0?FileInfo thumbnail:flags.1?FileInfo width:uint height:uint = ImageContent;

audioContent flags:# file:flags.0?FileInfo duration_ms:ulong = AudioContent;

enum SystemAction {
  unspecified = 0
  group_created = 1
  member_joined = 2
  member_left = 3
  group_dissolved = 4
};

systemContent action:SystemAction actor_id:int subject_id:int = SystemContent;

messageBody flags:# content:flags.0?MessageBodyContent = MessageBody;

messageBodyContent.text TextContent = MessageBodyContent;
messageBodyContent.image ImageContent = MessageBodyContent;
messageBodyContent.audio AudioContent = MessageBodyContent;
messageBodyContent.file FileInfo = MessageBodyContent;
messageBodyContent.system SystemContent = MessageBodyContent;
messageBodyContent.call CallRecord = MessageBodyContent;
messageBodyContent.sealed SealedMessage = MessageBodyContent;

// Each authenticated login publishes one X25519 public key. Keys are sorted bytewise.
deviceKey user_id:int public_key:bytes = DeviceKey;
publishDeviceKeyResponse = PublishDeviceKeyResponse;
getDeviceKeysResponse devices:Vector<DeviceKey> = GetDeviceKeysResponse;

// Only the two participating logins see the request. No session tokens leave the service.
securityDevice platform:int public_key:bytes login_ms:long = SecurityDevice;
historyTicket ticket:bytes source:int target:int source_key:bytes target_key:bytes
  created_ms:long expires_ms:long state:int count:long = HistoryTicket;
securityCenterData devices:Vector<SecurityDevice> tickets:Vector<HistoryTicket> = SecurityCenter;
securityCenterResponse flags:# center:flags.0?SecurityCenter = SecurityCenterResponse;
requestHistoryResponse flags:# center:flags.0?SecurityCenter = RequestHistoryResponse;
reviewHistoryResponse flags:# center:flags.0?SecurityCenter = ReviewHistoryResponse;
submitHistoryResponse flags:# center:flags.0?SecurityCenter = SubmitHistoryResponse;
historyGrant flags:# key:flags.0?MessageKey ticket:bytes source_key:bytes
  encapsulated:bytes wrapped_key:bytes = HistoryGrant;
historyBatchResponse messages:Vector<ChatMessage> grants:Vector<HistoryGrant> cursor:long = HistoryBatchResponse;
historyGrantsResponse grants:Vector<HistoryGrant> = HistoryGrantsResponse;

// One HPKE wrapping per device. Only the opaque attachment handle is visible to the store.
sealedKey public_key:bytes encapsulated:bytes wrapped_key:bytes = SealedKey;
sealedMessage sender_key:bytes keys:Vector<SealedKey> ciphertext:bytes file_id:bytes = SealedMessage;

chatMessage flags:#
  key:flags.0?MessageKey
  sender_id:int
  client_message_id:bytes
  created_at:long
  body:flags.1?MessageBody
  // Project these fields for the viewer. Only the author may see aggregate receipts.
  // An embedded receipt must omit its key and use this message's key.
  my_receipt:flags.2?Receipt
  author_summary:flags.3?ReceiptSummary
= ChatMessage;

enum SendState {
  unspecified = 0
  accepted = 1
  sent = 2
  failed = 3
  not_found = 4
};

// Only SENT carries a server key and creation time. NOT_FOUND is query-only.
sendMessageResponse flags:# key:flags.0?MessageKey created_at:long
  client_message_id:bytes
  state:SendState
  failure:ErrorCode
= SendMessageResponse;

getSendStatusResponse result:SendMessageResponse = GetSendStatusResponse;

getHistoryRequestSeek.aroundMessageId long = GetHistoryRequestSeek;
getHistoryRequestSeek.afterMessageId long = GetHistoryRequestSeek;

getHistoryResponse flags:#
  messages:Vector<ChatMessage>
  page:flags.0?PageInfo
  has_newer:Bool
= GetHistoryResponse;

deleteMessagesResponse deleted_message_ids:Vector<long> = DeleteMessagesResponse;

clearPrivateHistoryResponse conversation_id:long through_message_id:long = ClearPrivateHistoryResponse;

messagesDeleted conversation_id:long message_ids:Vector<long> = MessagesDeleted;

---functions---

publishDeviceKey public_key:bytes = PublishDeviceKeyResponse;
getDeviceKeys peer_id:int = GetDeviceKeysResponse;
securityCenter = SecurityCenterResponse;
requestHistory source_key:bytes ticket:bytes = RequestHistoryResponse;
reviewHistory ticket:bytes approve:Bool = ReviewHistoryResponse;
historyBatch ticket:bytes = HistoryBatchResponse;
submitHistory ticket:bytes cursor:long grants:Vector<HistoryGrant> = SubmitHistoryResponse;
historyGrants keys:Vector<MessageKey> = HistoryGrantsResponse;

// The server assigns identity and time. Clients cannot submit system events or call records.
sendMessage flags:#
  conversation_id:long
  client_message_id:bytes
  body:flags.0?MessageBody
  allow_pending:flags.1?true
= SendMessageResponse;

getSendStatus conversation_id:long client_message_id:bytes = GetSendStatusResponse;

getHistory flags:#
  conversation_id:long
  pagination:flags.0?SnapshotPage
  include_media:Bool
  seek:flags.1?GetHistoryRequestSeek
= GetHistoryResponse;

// An empty list must never mean delete all.
deleteMessages
  operation_id:bytes
  conversation_id:long
  message_ids:Vector<long>
  for_everyone:Bool
= DeleteMessagesResponse;

// An explicit two-sided private chat clear, bounded by the message visible at confirmation.
clearPrivateHistory
  operation_id:bytes
  conversation_id:long
  through_message_id:long
= ClearPrivateHistoryResponse;
