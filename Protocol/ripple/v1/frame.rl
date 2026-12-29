module frame;
import auth;
import call;
import error;
import group;
import sync;
import user;

// A connection declares its layer once, before any authenticated requests.
frame request_id:ulong packet:FramePacket = Frame;
invokeWithLayer layer:uint query:HelloRequest = FramePacket;
packet.request Request = FramePacket;
packet.response Response = FramePacket;
packet.event Event = FramePacket;
packet.ping Ping = FramePacket;
packet.pong Pong = FramePacket;

ping = Ping;
pong server_time:long = Pong;

fault Error;
event.sync SyncEvent = Event;
event.revoked SessionRevoked = Event;
event.call CallEvent = Event;
event.groupListChanged GroupListChanged = Event;
event.inboxChanged InboxChanged = Event;
event.profileChanged ProfileChanged = Event;
event.profileAccessChanged ProfileAccessChanged = Event;

// Coalesced hint only. Fetch under current authorization.
inboxChanged = InboxChanged;
