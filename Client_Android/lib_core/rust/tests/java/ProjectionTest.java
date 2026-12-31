package com.roy.android.ripple.core;

// Compiled only by the host JNI test, together with the production Java classes.
public final class ProjectionTest {
  public final DirectReply direct = new DirectReply();
  public final GroupReply group = new GroupReply();
  public final ContactReply contacts = new ContactReply();
  public final DialogReply dialogs = new DialogReply();

  private static void require(final boolean condition) {
    if (!condition) {
      throw new AssertionError();
    }
  }

  public void verifyChanges(final long[] revisions, final long[] access) {
    final RippleClient.ProfileChanges changed = new RippleClient.ProfileChanges(revisions);
    require(!changed.accessChanged && 1 == changed.revisions.size() && 4294967297L == changed.revisions.get(37));
    final RippleClient.ProfileChanges revoked = new RippleClient.ProfileChanges(access);
    require(revoked.accessChanged && revoked.revisions.isEmpty());
  }

  public void verify() {
    require(direct.accepted);
    require(129 == direct.dialogs.size());
    final DirectReply.Dialog first = direct.dialogs.get(0);
    require(37 == first.peer && 6 == first.revision && 5 == first.unread);
    require("涟音🌊".equals(first.last.text) && 13 == first.last.id && 19 == first.last.sender && 29 == first.last.time);
    require(null != first.last.clientId && first.last.isRead() && first.last.delivered);
    require(4 == direct.messages.size() && direct.hasNewer && 7 == direct.cursor[0]);
    final RippleClient.Message picture = direct.messages.get(0);
    require(picture.isImage() && 640 == picture.width && 480 == picture.height);
    require(1024 == picture.sizeBytes && 16 == picture.getIdFile().length && 32 == picture.getSha256().length);
    require(direct.messages.get(1).isAudio() && 1200 == direct.messages.get(1).durationMs);
    require(direct.messages.get(2).isVideo());
    final RippleClient.Message call = direct.messages.get(3);
    require(call.isCall() && 2 == call.callKind && 5 == call.callResult && 62500L == call.durationMs);
    require(!call.isVideo() && !call.isAudio() && !call.isImage() && !picture.isCall());

    require(1 == contacts.entries.size());
    final ContactReply.Contact contact = contacts.entries.get(0);
    require(37 == contact.id && 51 == contact.applicationId && contact.incoming && contact.pending);
    require("涟音🌊".equals(contact.nickname) && 17 == contact.profile.revision && 1024 == contact.profile.getSizeBytes());
    require("个签 🌊".equals(contact.profile.bio));
    require("自由 🌊".equals(contact.profile.gender));
    require(16 == contact.profile.getIdAvatar().length && 32 == contact.profile.getSha256().length);

    require(group.watching && group.muted.contains(3));
    final GroupReply.Group room = group.groups.get(0);
    require(GroupReply.APPROVAL == room.policy && 1 == room.requests && 8 == room.unread);
    require(group.pending && 1 == group.applications.size());
    final GroupReply.Application request = group.applications.get(0);
    require(2147483648L == request.id && 37 == request.applicant && "涟音🌊".equals(request.nickname));
    require(2 == group.groups.size() && "涟音🌊".equals(group.groups.get(0).description));
    require(3 == group.groups.get(1).id && 2 == group.groups.get(1).avatar.length);
    require("涟音🌊".equals(group.members.get(37)));
    require(group.profiles.get(37).hasAvatar() && 17 == group.profiles.get(37).revision);
    require("自由 🌊".equals(group.profiles.get(37).gender));
    require(1 == group.messages.size() && "涟音🌊".equals(group.messages.get(0).text));
    require(7 == group.cursor[0] && group.hasNewer);
    require(4 == group.messages.get(0).readCount && 11 == group.messages.get(0).recipients);

    require(2 == dialogs.rows.size() && dialogs.more && !dialogs.conflict);
    final DialogReply.Row row = dialogs.rows.get(0);
    require(37 == row.room && "涟音🌊".equals(row.draft) && -1 == row.hiddenThrough);
    require((DialogReply.PINNED | DialogReply.ARCHIVED) == row.flags);
    require(-3 == dialogs.rows.get(1).room && DialogReply.MUTED == dialogs.rows.get(1).flags);
  }
}
