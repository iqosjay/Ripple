package com.roy.android.ripple.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** One bounded RPC response. The native layer never retains a Java reference. */
public final class GroupReply {
  public static final int CREATE = 40;
  public static final int LIST = 42;
  public static final int MEMBERS = 43;
  public static final int JOIN = 44;
  public static final int LEAVE = 47;
  public static final int DISSOLVE = 48;
  public static final int MUTE = 51;
  public static final int SEND = 60;
  public static final int HISTORY = 61;

  public static final class Group {
    public final int id;
    public final int owner;
    public final String name;
    public final long revision;

    public Group(final int id, final int owner, final String name, final long revision) {
      this.id = id;
      this.owner = owner;
      this.name = name;
      this.revision = revision;
    }
  }

  public final List<Group> groups = new ArrayList<>();
  public final Map<Integer, String> members = new HashMap<>();
  public final Set<Integer> muted = new HashSet<>();
  public boolean watching;
  public final List<DemoClient.Message> messages = new ArrayList<>();
  public byte[] cursor = new byte[0];
  public int status = DemoClient.INVALID;
  public int groupId;

  private void addGroup(final int id, final int owner, final byte[] name, final long revision) {
    groups.add(new Group(id, owner, new String(name, StandardCharsets.UTF_8), revision));
    groupId = id;
  }

  private void addMember(final int id, final byte[] nickname) {
    members.put(id, new String(nickname, StandardCharsets.UTF_8));
  }

  private void settings(final boolean watching, final int[] ids) {
    this.watching = watching;
    for (final int id : ids) {
      muted.add(id);
    }
  }

  private void addMessage(final long id, final long time, final int sender, final byte[] text) {
    messages.add(new DemoClient.Message(id, time, sender, text, null, 0, 0, 0, 0, null, null, false));
  }

  private void next(final byte[] value) {
    cursor = value;
  }
}
