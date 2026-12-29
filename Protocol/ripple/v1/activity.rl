module activity;
import common;

// These states belong to live private chats, never to history or the sync cursor.
enum ChatAction {
  idle = 0
  typing = 1
  recording_audio = 2
  recording_video = 3
  thinking = 4
};

@since(2) setChatActionResponse = SetChatActionResponse;

---functions---

// The requester identifies the recipient. Idle clears this connection's own action.
@since(2) setChatAction peer_id:int action:ChatAction = SetChatActionResponse;
