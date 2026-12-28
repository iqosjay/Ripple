module receipt;
import common;
import user;

// Only ChatMessage.my_receipt inherits the parent key in layer 3. Standalone receipts carry their key.
// Count each user once. A missing timestamp indicates an unconfirmed state.
receipt flags:# key:flags.0?MessageKey user_id:int delivered_at:flags.1?long read_at:flags.2?long = Receipt;

receiptSummary recipients:uint delivered:uint read:uint = ReceiptSummary;
@recode(3) receiptSummary recipients:varuint delivered:varuint read:varuint = ReceiptSummary;

reportDeliveredResponse receipts:Vector<Receipt> = ReportDeliveredResponse;

reportReadResponse receipts:Vector<Receipt> = ReportReadResponse;

reader flags:# user:flags.0?User read_at:long = Reader;

listReadersResponse flags:#
  summary:flags.0?ReceiptSummary
  readers:Vector<Reader>
  page:flags.1?PageInfo
= ListReadersResponse;

receiptChanged flags:#
  receipt:flags.0?Receipt
  // Omit this field when syncing a reader's own receipt.
  author_summary:flags.1?ReceiptSummary
= ReceiptChanged;

---functions---

// Report explicit IDs only. The final item is not a read watermark.
reportDelivered conversation_id:long message_ids:Vector<long> = ReportDeliveredResponse;

reportRead conversation_id:long message_ids:Vector<long> = ReportReadResponse;

// Only the author can request the list of readers for this message.
listReaders flags:# key:flags.0?MessageKey page:flags.1?PageRequest = ListReadersResponse;
