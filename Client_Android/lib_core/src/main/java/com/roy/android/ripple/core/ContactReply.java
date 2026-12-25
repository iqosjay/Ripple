package com.roy.android.ripple.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

public final class ContactReply {
  public static final int LIST = 30;
  public static final int REQUEST = 31;
  public static final int DECIDE = 32;

  public static final class Contact {
    public final long applicationId;
    public final int id;
    public final String nickname;
    public final boolean incoming;
    public final boolean pending;

    public Contact(final long applicationId, final int id, final String nickname, final boolean incoming, final boolean pending) {
      this.applicationId = applicationId;
      this.id = id;
      this.nickname = nickname;
      this.incoming = incoming;
      this.pending = pending;
    }
  }

  public final List<Contact> entries = new ArrayList<>();
  public int status = DemoClient.INVALID;

  private void add(final long applicationId, final int id, final byte[] name, final boolean incoming, final boolean pending) {
    entries.add(new Contact(applicationId, id, new String(name, StandardCharsets.UTF_8), incoming, pending));
  }
}
