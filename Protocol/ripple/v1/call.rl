module call;

enum CallKind {
  unspecified = 0
  voice = 1
  video = 2
};

enum CallState {
  unspecified = 0
  ringing = 1
  accepted = 2
  rejected = 3
  cancelled = 4
  ended = 5
  missed = 6
  busy = 7
};

callRecord call_id:bytes kind:CallKind result:CallState started_at:long duration_ms:ulong = CallRecord;

watchCallsResponse = WatchCallsResponse;

startCallResponse state:CallState = StartCallResponse;

// Only the two accepted endpoints get temporary credentials, never the signing key.
callIce urls:Vector<string> username:string credential:string = CallIce;

changeCallResponse flags:# state:CallState ice:flags.0?CallIce = ChangeCallResponse;

iceCandidate flags:# candidate:string sdp_mid:string sdp_mline_index:flags.0?uint = IceCandidate;

signal flags:# call_id:bytes sequence:ulong content:flags.0?SignalContent = Signal;

signalContent.offerSdp string = SignalContent;
signalContent.answerSdp string = SignalContent;
signalContent.candidate IceCandidate = SignalContent;

sendSignalResponse = SendSignalResponse;

// Live signaling is not replayed or written to message history.
callEvent flags:#
  call_id:bytes
  peer_id:int
  kind:CallKind
  update:flags.0?CallEventUpdate
  ice:flags.1?CallIce
= CallEvent;

callEventUpdate.state CallState = CallEventUpdate;
callEventUpdate.signal Signal = CallEventUpdate;

---functions---

// The authenticated interactive or notification connection opts in. Never route calls to a file transfer.
watchCalls enabled:Bool = WatchCallsResponse;

startCall call_id:bytes peer_id:int kind:CallKind = StartCallResponse;

changeCall call_id:bytes operation_id:bytes state:CallState = ChangeCallResponse;

sendSignal flags:# signal:flags.0?Signal = SendSignalResponse;
