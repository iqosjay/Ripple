module common;
layer 3;

// Use Unix milliseconds in UTC and 16-byte UUIDs in network byte order.
enum Platform {
  unspecified = 0
  android = 1
  windows_cli = 2
  windows_desktop = 3
};

enum ConversationType {
  unspecified = 0
  private = 1
  group = 2
};

// The composite identity survives reconnects and resynchronization.
messageKey conversation_id:long message_id:long = MessageKey;

// Bind opaque cursors to the viewer and filters. An empty cursor starts the first page.
pageRequest cursor:bytes limit:uint = PageRequest;
@recode(3) pageRequest cursor:bytes limit:varuint = PageRequest;

pageInfo next_cursor:bytes has_more:Bool = PageInfo;

// Use one consistent visibility boundary for snapshot pages and history.
snapshotPage flags:# snapshot_id:bytes page:flags.0?PageRequest = SnapshotPage;
