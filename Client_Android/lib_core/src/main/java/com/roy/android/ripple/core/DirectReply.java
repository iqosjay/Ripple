package com.roy.android.ripple.core;

import java.util.ArrayList;
import java.util.List;

/** Narrow projection of authenticated private chat operations for email accounts. */
public final class DirectReply {
  public static final int LIST = 50;
  public static final int SEND = 60;
  public static final int HISTORY = 61;
  public static final int DELETE = 62;
  public static final int CLEAR_PRIVATE_HISTORY = 63;
  public static final int READ = 71;

  public static final class Dialog {
    public final int peer;
    public final long revision;
    public final int unread;
    public final RippleClient.Message last;

    public Dialog(final int peer, final long revision, final int unread, final RippleClient.Message last) {
      this.peer = peer;
      this.revision = revision;
      this.unread = unread;
      this.last = last;
    }
  }

  public int status = RippleClient.INVALID;
  public boolean accepted;
  public byte[] cursor = new byte[0];
  public final List<RippleClient.Message> messages = new ArrayList<>();
  public final List<Dialog> dialogs = new ArrayList<>();

  private void add(final int peer, final long revision, final int unread, final RippleClient.Message message) {
    if (0 < revision) {
      dialogs.add(new Dialog(peer, revision, unread, message));
    } else {
      messages.add(message);
    }
  }

  public boolean hasNewer;

  private void accept() {
    accepted = true;
  }

  private void next(final byte[] value, final boolean newer) {
    hasNewer = newer;
    cursor = value;
  }
}
