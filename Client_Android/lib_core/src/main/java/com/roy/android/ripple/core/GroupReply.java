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
  public static final int MAX_AVATAR_BYTES = 256 * 1024;
  public static final int CREATE = 40;
  public static final int GET = 41;
  public static final int LIST = 42;
  public static final int MEMBERS = 43;
  public static final int JOIN = 44;
  public static final int APPLICATIONS = 45;
  public static final int DECIDE = 46;
  public static final int UPDATE = 49;
  public static final int READ = 71;
  public static final int OPEN = 1;
  public static final int APPROVAL = 2;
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
    public final String description;
    public final byte[] avatarId;
    public final byte[] avatar;
    public final int policy;
    public final int requests;
    public final int unread;

    public Group(final int id, final int owner, final String name, final long revision) {
      this(id, owner, name, revision, "", new byte[0], new byte[0]);
    }

    public Group(final int id, final int owner, final String name, final long revision, final String description, final byte[] avatarId, final byte[] avatar) {
      this(id, owner, name, revision, description, avatarId, avatar, OPEN, 0, 0);
    }

    private Group(final int id, final int owner, final String name, final long revision, final String description, final byte[] avatarId, final byte[] avatar,
                  final int policy, final int requests, final int unread) {
      this.policy = policy;
      this.requests = requests;
      this.unread = unread;
      this.id = id;
      this.owner = owner;
      this.name = name;
      this.revision = revision;
      this.description = description;
      this.avatarId = avatarId;
      this.avatar = avatar;
    }
  }

  public static final class Application {
    public final long id;
    public final int applicant;
    public final String nickname;

    private Application(final long id, final int applicant, final byte[] nickname) {
      this.id = id;
      this.applicant = applicant;
      this.nickname = new String(nickname, StandardCharsets.UTF_8);
    }
  }

  public boolean pending;
  public final List<Application> applications = new ArrayList<>();

  private void application(final long id, final int applicant, final byte[] nickname, final boolean joining) {
    if (joining) {
      pending = true;
    } else {
      applications.add(new Application(id, applicant, nickname));
    }
  }

  public final List<Group> groups = new ArrayList<>();
  public final Map<Integer, String> members = new HashMap<>();
  public final Map<Integer, RippleClient.Profile> profiles = new HashMap<>();
  public final Set<Integer> muted = new HashSet<>();
  public boolean watching;
  public final List<RippleClient.Message> messages = new ArrayList<>();
  public byte[] cursor = new byte[0];
  public int status = RippleClient.INVALID;
  public int groupId;

  private void addGroup(final int id, final int owner, final byte[] name, final long revision, final byte[] description, final byte[] avatarId, final byte[] avatar,
                        final int policy, final int requests, final int unread) {
    groups.add(new Group(id, owner, new String(name, StandardCharsets.UTF_8), revision, new String(description, StandardCharsets.UTF_8), avatarId, avatar, policy, requests, unread));
    groupId = id;
  }

  private void addMember(final RippleClient.Profile profile) {
    members.put(profile.id, profile.nickname);
    profiles.put(profile.id, profile);
  }

  private void settings(final boolean watching, final int[] ids) {
    this.watching = watching;
    for (final int id : ids) {
      muted.add(id);
    }
  }

  private void addMessage(final RippleClient.Message message) {
    messages.add(message);
  }

  public boolean hasNewer;

  private void next(final byte[] value, final boolean newer) {
    hasNewer = newer;
    cursor = value;
  }
}
