package com.roy.android.ripple.core;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** One local snapshot of the authenticated device's durable private-message queue. */
public final class DeliveryReply {
  public static final int SUBMITTED = 0;
  public static final int ACCEPTED = 1;
  public static final int SENT = 2;
  public static final int FAILED = 3;

  public static final class Record {
    public final int peer;
    public final int state;
    public final int failure;
    public final byte[] operation;
    // A withdrawn message has no body. Never synthesize a replacement preview for it.
    public final RippleClient.Message row;

    public Record(final int peer, final int state, final int failure, final byte[] operation, final RippleClient.Message row) {
      this.peer = peer;
      this.state = state;
      this.failure = failure;
      this.operation = operation;
      this.row = row;
    }
  }

  public int status = RippleClient.INVALID;
  public final List<Record> records = new ArrayList<>();
  public final Map<Integer, long[]> deleted = new HashMap<>();

  private void add(final int peer, final int state, final int failure, final byte[] operation, final RippleClient.Message row) {
    records.add(new Record(peer, state, failure, operation, row));
  }

  private void remove(final int peer, final long[] ids) {
    deleted.put(peer, ids);
  }
}
