package com.roy.android.ripple.core;

import java.util.ArrayList;
import java.util.List;

public final class ContactReply {
  public static final int LIST = 30;
  public static final int REQUEST = 31;
  public static final int DECIDE = 32;

  public static final class Contact {
    public final long applicationId;
    public final RippleClient.Profile profile;
    public final int id;
    public final String nickname;
    public final String remark;
    public final boolean incoming;
    public final boolean pending;

    public Contact(final long applicationId, final RippleClient.Profile profile, final boolean incoming, final boolean pending) {
      this(applicationId, profile, incoming, pending, "");
    }

    public Contact(final long applicationId, final RippleClient.Profile profile, final boolean incoming, final boolean pending, final String remark) {
      this.applicationId = applicationId;
      this.profile = profile;
      this.id = profile.id;
      this.remark = remark;
      this.nickname = remark.isEmpty() ? profile.nickname : remark;
      this.incoming = incoming;
      this.pending = pending;
    }
  }

  public final List<Contact> entries = new ArrayList<>();
  public int status = RippleClient.INVALID;

  private void add(final long applicationId, final RippleClient.Profile profile, final boolean incoming, final boolean pending, final String remark) {
    entries.add(new Contact(applicationId, profile, incoming, pending, remark));
  }
}
