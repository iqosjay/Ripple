package com.roy.android.ripple.core;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;

// Blocking calls, including close(), belong on the same worker. Reopen after a transport failure.
public final class RippleClient implements AutoCloseable {
  public static final int OK = RippleCore.OK;
  public static final int INVALID = RippleCore.INVALID_INPUT;
  public static final int IO_ERROR = RippleCore.IO_ERROR;
  public static final int TIMEOUT = RippleCore.TIMEOUT;
  public static final int TLS_ERROR = RippleCore.TLS_ERROR;
  public static final int PROTOCOL_ERROR = RippleCore.PROTOCOL_ERROR;
  public static final int INVALID_CODE = 6;
  public static final int RATE_LIMITED = 7;
  public static final int REJECTED = 8;
  public static final int UNSUPPORTED = 9;
  public static final int UNAVAILABLE = 10;
  public static final int NOT_FOUND = 11;
  public static final int PERMISSION_DENIED = 12;
  public static final int CALL_BUSY = 13;
  public static final int PEER_OFFLINE = 14;
  public static final int CURSOR_EXPIRED = 15;
  public static final int PENDING = 16;
  public static final int MAX_MEDIA_BYTES = 16 * 1024 * 1024;
  public static final int MAX_AVATAR_BYTES = 1024 * 1024;
  public static final int MAX_MESSAGE_IDS = 256;

  public static final class ChatAction {
    public static final int IDLE = 0;
    public static final int TYPING = 1;
    public static final int AUDIO = 2;
    public static final int VIDEO = 3;
    public static final int THINKING = 4;

    public final int peer;
    public final int kind;
    public final int remainingMs;

    private ChatAction(final int peer, final int kind, final int remainingMs) {
      this.peer = peer;
      this.kind = kind;
      this.remainingMs = remainingMs;
    }
  }

  // Credentials are scoped to one accepted call and never enter the account cache.
  public static final class CallIce {
    private final String[] urls;
    public final String username;
    public final String credential;

    public CallIce(final String[] urls, final String username, final String credential) {
      this.urls = urls.clone();
      this.username = username;
      this.credential = credential;
    }

    public String[] getURLs() {
      return urls.clone();
    }
  }

  public static final class CallEvent {
    public final byte[] id;
    public final int peer;
    public final int kind;
    public final int state;
    public final long sequence;
    public final int type;
    public final String data;
    public final String mid;
    public final int line;

    public CallEvent(
      final byte[] id, final int peer, final int kind, final int state, final long sequence,
      final int type, final byte[] data, final byte[] mid, final int line
    ) {
      this.id = id.clone();
      this.peer = peer;
      this.kind = kind;
      this.state = state;
      this.sequence = sequence;
      this.type = type;
      this.data = new String(data, StandardCharsets.UTF_8);
      this.mid = new String(mid, StandardCharsets.UTF_8);
      this.line = line;
    }
  }

  public static final class ProfileChanges {
    public final boolean accessChanged;
    public final Map<Integer, Long> revisions = new HashMap<>();

    ProfileChanges(final long[] changes) {
      accessChanged = 0 != changes[0];
      for (int index = 1; index < changes.length; index += 2) {
        revisions.put((int) changes[index], changes[index + 1]);
      }
    }
  }

  public static final class Profile {
    public final int id;
    public final String nickname;
    public final String bio;
    public final String gender;
    public final long revision;
    private final byte[] idAvatar;
    private final byte[] sha256;
    private final int sizeBytes;

    public Profile(
      final int id, final byte[] nickname, final long revision, final byte[] idAvatar, final byte[] sha256, final int sizeBytes,
      final byte[] bio, final byte[] gender
    ) {
      this.id = id;
      this.nickname = new String(nickname, StandardCharsets.UTF_8);
      this.bio = new String(bio, StandardCharsets.UTF_8);
      this.gender = new String(gender, StandardCharsets.UTF_8);
      this.revision = revision;
      this.idAvatar = idAvatar.clone();
      this.sha256 = sha256.clone();
      this.sizeBytes = sizeBytes;
    }

    public byte[] getIdAvatar() {
      return idAvatar.clone();
    }

    public byte[] getSha256() {
      return sha256.clone();
    }

    public int getSizeBytes() {
      return sizeBytes;
    }

    public boolean hasAvatar() {
      return 0 < sizeBytes;
    }
  }

  public static final class Message {
    // Local-only values match MessageIssue in the shared Rust client.
    public static final int MISSING_KEY = 1;
    public static final int INVALID_MESSAGE = 2;
    private static final byte[] EMPTY = new byte[0];

    public final long id;
    public final long time;
    public final int sender;
    public final String text;
    public final String mimeType;
    public final int width;
    public final int height;
    public final long durationMs;
    public final long sizeBytes;
    private final byte[] idFile;
    private final byte[] sha256;
    private final boolean read;
    public final int readCount;
    public final int recipients;
    public final int callKind;
    public final int callResult;
    public final int messageIssue;
    public final boolean delivered;
    public final UUID clientId;

    public Message(
      final long id,
      final long time,
      final int sender,
      final byte[] text,
      final byte[] mimeType,
      final int width,
      final int height,
      final long durationMs,
      final long sizeBytes,
      final byte[] idFile,
      final byte[] sha256,
      final boolean read
    ) {
      this(id, time, sender, text, mimeType, width, height, durationMs, sizeBytes, idFile, sha256, read, read, null);
    }

    public Message(
      final long id,
      final long time,
      final int sender,
      final byte[] text,
      final byte[] mimeType,
      final int width,
      final int height,
      final long durationMs,
      final long sizeBytes,
      final byte[] idFile,
      final byte[] sha256,
      final boolean read,
      final boolean delivered,
      final byte[] operation
    ) {
      this(id, time, sender, text, mimeType, width, height, durationMs, sizeBytes, idFile, sha256, read, delivered, operation, 0, 0);
    }

    public Message(
      final long id,
      final long time,
      final int sender,
      final byte[] text,
      final byte[] mimeType,
      final int width,
      final int height,
      final long durationMs,
      final long sizeBytes,
      final byte[] idFile,
      final byte[] sha256,
      final boolean read,
      final boolean delivered,
      final byte[] operation,
      final int readCount,
      final int recipients
    ) {
      this(id, time, sender, text, mimeType, width, height, durationMs, sizeBytes, idFile, sha256, read, delivered, operation, readCount, recipients, 0, 0, 0);
    }

    public Message(
      final long id,
      final long time,
      final int sender,
      final byte[] text,
      final byte[] mimeType,
      final int width,
      final int height,
      final long durationMs,
      final long sizeBytes,
      final byte[] idFile,
      final byte[] sha256,
      final boolean read,
      final boolean delivered,
      final byte[] operation,
      final int readCount,
      final int recipients,
      final int callKind,
      final int callResult,
      final int messageIssue
    ) {
      this.messageIssue = messageIssue;
      this.callKind = callKind;
      this.callResult = callResult;
      this.readCount = readCount;
      this.recipients = recipients;
      if (null != operation && 16 == operation.length) {
        final ByteBuffer buffer = ByteBuffer.wrap(operation);
        this.clientId = new UUID(buffer.getLong(), buffer.getLong());
      } else {
        this.clientId = null;
      }
      this.delivered = delivered || read;
      this.id = id;
      this.time = time;
      this.sender = sender;
      this.text = null == text ? "" : new String(text, StandardCharsets.UTF_8);
      this.mimeType = null == mimeType ? "" : new String(mimeType, StandardCharsets.UTF_8);
      this.width = width;
      this.height = height;
      this.durationMs = durationMs;
      this.sizeBytes = sizeBytes;
      this.idFile = null == idFile ? EMPTY : idFile.clone();
      this.sha256 = null == sha256 ? EMPTY : sha256.clone();
      this.read = read;
    }

    private Message(final Message source) {
      id = source.id;
      time = source.time;
      sender = source.sender;
      text = source.text;
      mimeType = source.mimeType;
      width = source.width;
      height = source.height;
      durationMs = source.durationMs;
      sizeBytes = source.sizeBytes;
      idFile = source.idFile;
      sha256 = source.sha256;
      read = true;
      readCount = source.readCount;
      recipients = source.recipients;
      callKind = source.callKind;
      callResult = source.callResult;
      messageIssue = source.messageIssue;
      delivered = true;
      clientId = source.clientId;
    }

    // In a private conversation this is the state of the sole recipient.
    public boolean isRead() {
      return read;
    }

    public Message asRead() {
      return read ? this : new Message(this);
    }

    public boolean sameContent(final Message other) {
      return null != other && id == other.id && time == other.time && sender == other.sender && read == other.read &&
        delivered == other.delivered && readCount == other.readCount && recipients == other.recipients && java.util.Objects.equals(clientId, other.clientId) &&
        width == other.width && height == other.height && durationMs == other.durationMs && sizeBytes == other.sizeBytes &&
        messageIssue == other.messageIssue && callKind == other.callKind && callResult == other.callResult && text.equals(other.text) && mimeType.equals(other.mimeType) &&
        java.util.Arrays.equals(idFile, other.idFile) && java.util.Arrays.equals(sha256, other.sha256);
    }

    public boolean sameAttachment(final Message other) {
      return null != other && id == other.id && 0 < idFile.length && java.util.Arrays.equals(idFile, other.idFile);
    }

    public boolean isCall() {
      return 0 != callKind;
    }

    public boolean isImage() {
      return "image/jpeg".equals(mimeType);
    }

    public boolean isAudio() {
      return mimeType.startsWith("audio/");
    }

    public boolean isVideo() {
      return "video/mp4".equals(mimeType);
    }

    public byte[] getIdFile() {
      return idFile.clone();
    }

    public byte[] getSha256() {
      return sha256.clone();
    }
  }

  // Publish and detach under a separate lock so UI signals never wait for a blocking network call.
  private final Object lockSignal = new Object();
  private boolean wakePending;
  private long handle;
  private int statusDownload = UNAVAILABLE;

  public RippleClient() {}

  public synchronized int open(final String ip, final int port, final byte[] pemCA, final byte[] idDevice) {
    close();
    if (null == ip || 7 > ip.length() || 15 < ip.length() || 1 > port || 65535 < port) {
      return INVALID;
    }
    final long[] connection = new long[1];
    final int result = nativeOpen(connection, ip.getBytes(StandardCharsets.UTF_8), port, pemCA, idDevice);
    synchronized (lockSignal) {
      handle = connection[0];
      if (0 != handle && wakePending) {
        wakePending = false;
        nativeWake(handle);
      }
    }
    return result;
  }

  private int check(final int result) {
    if (IO_ERROR == result || TIMEOUT == result || TLS_ERROR == result || PROTOCOL_ERROR == result) {
      close();
    }
    return result;
  }

  public synchronized int setContactRemark(final int peer, final String remark) {
    if (null == remark || 64 < remark.length() || !StandardCharsets.UTF_8.newEncoder().canEncode(remark)) {
      return INVALID;
    }
    return check(nativeSetContactRemark(handle, peer, remark.getBytes(StandardCharsets.UTF_8)));
  }

  private static native int nativeSetContactRemark(final long handle, final int peer, final byte[] remark);

  public synchronized int watchCalls(final boolean enabled) {
    return check(nativeWatchCalls(handle, enabled));
  }

  // The state-changing RPCs return a positive CallState or a negated status.
  public synchronized int startCall(final byte[] id, final int peer, final int kind) {
    final int state = nativeStartCall(handle, id, peer, kind);
    return 0 > state ? -check(-state) : state;
  }

  public synchronized int changeCall(final byte[] id, final byte[] operation, final int state) {
    final int result = nativeChangeCall(handle, id, operation, state);
    return 0 > result ? -check(-result) : result;
  }

  public synchronized int sendSignal(final byte[] id, final long sequence, final int type, final String data, final String mid, final int line) {
    if (null == data || null == mid || 65536 < data.length() || 256 < mid.length()) {
      return INVALID;
    }
    return check(nativeSendSignal(handle, id, sequence, type, data.getBytes(StandardCharsets.UTF_8), mid.getBytes(StandardCharsets.UTF_8), line));
  }

  public synchronized CallEvent takeCallEvent() {
    return 0 == handle ? null : nativeTakeCallEvent(handle);
  }

  public synchronized CallIce takeCallIce(final byte[] id) {
    return 0 == handle ? null : nativeTakeCallIce(handle, id);
  }

  private static native int nativeWatchCalls(final long handle, final boolean enabled);
  private static native int nativeStartCall(final long handle, final byte[] id, final int peer, final int kind);
  private static native int nativeChangeCall(final long handle, final byte[] id, final byte[] operation, final int state);
  private static native int nativeSendSignal(
    final long handle, final byte[] id, final long sequence, final int type, final byte[] data, final byte[] mid, final int line
  );
  private static native CallEvent nativeTakeCallEvent(final long handle);
  private static native CallIce nativeTakeCallIce(final long handle, final byte[] id);

  public synchronized byte[] security(final int method, final int platform, final String ticket, final String code) {
    if (0 == handle) {
      return null;
    }
    return nativeSecurity(handle, method, platform, ticket.getBytes(java.nio.charset.StandardCharsets.US_ASCII), code.getBytes(java.nio.charset.StandardCharsets.US_ASCII));
  }

  private static native byte[] nativeSecurity(final long handle, final int method, final int platform, final byte[] ticket, final byte[] code);

  public synchronized boolean takeInboxChange() {
    return 0 != handle && nativeTakeInboxChange(handle);
  }

  public synchronized int setChatAction(final int peer, final int kind) {
    if (1 >= peer || ChatAction.IDLE > kind || ChatAction.VIDEO < kind) {
      return INVALID;
    }
    return check(nativeSetChatAction(handle, peer, kind));
  }

  public synchronized ChatAction[] takeChatActions() {
    final int[] data = 0 == handle ? null : nativeTakeChatActions(handle);
    if (null == data || 0 != data.length % 3) {
      return null;
    }
    final ChatAction[] actions = new ChatAction[data.length / 3];
    for (int index = 0; index < actions.length; ++index) {
      final int offset = index * 3;
      actions[index] = new ChatAction(data[offset], data[offset + 1], data[offset + 2]);
    }
    return actions;
  }

  private static native int nativeSetChatAction(final long handle, final int peer, final int kind);
  private static native int[] nativeTakeChatActions(final long handle);

  public synchronized ProfileChanges takeProfileChanges() {
    final long[] changes = 0 == handle ? null : nativeTakeProfileChanges(handle);
    return null == changes ? null : new ProfileChanges(changes);
  }

  public synchronized DialogReply dialogs(
    final int room, final long revision, final String draft, final int mask, final int flags, final long hiddenThrough
  ) {
    final DialogReply reply = new DialogReply();
    final byte[] text = null == draft ? null : draft.getBytes(StandardCharsets.UTF_8);
    reply.status = check(nativeDialogs(handle, room, revision, text, mask, flags, hiddenThrough, reply));
    return reply;
  }

  public synchronized DirectReply direct(
    final int method, final int peer, final byte[] operation, final String text, final byte[] cursor, final long[] ids, final boolean everyone, final long around, final long after
  ) {
    final DirectReply reply = new DirectReply();
    reply.status = check(nativeDirect(handle, method, peer, operation, text.getBytes(StandardCharsets.UTF_8), cursor, ids, everyone, around, after, reply));
    return reply;
  }

  public synchronized ContactReply contacts(final int method, final long id, final byte[] operation, final boolean accept) {
    final ContactReply reply = new ContactReply();
    reply.status = check(nativeContacts(handle, method, id, operation, accept, reply));
    return reply;
  }

  public synchronized GroupReply group(
    final int method,
    final int id,
    final byte[] operation,
    final String text,
    final byte[] cursor,
    final String description,
    final byte[] avatar, final long around, final long after
  ) {
    return group(method, id, operation, text, cursor, description, avatar, around, after, 0, false, 0, false, null);
  }

  public synchronized GroupReply group(
    final int method,
    final int id,
    final byte[] operation,
    final String text,
    final byte[] cursor,
    final String description,
    final byte[] avatar,
    final long around,
    final long after,
    final int policy,
    final boolean changeAvatar,
    final long application,
    final boolean accept,
    final long[] readIds
  ) {
    final GroupReply reply = new GroupReply();
    reply.groupId = id;
    reply.status = check(nativeGroup(
      handle, method, id, operation, text.getBytes(StandardCharsets.UTF_8), cursor, description.getBytes(StandardCharsets.UTF_8), avatar, around, after,
      policy, changeAvatar, application, accept, readIds, reply
    ));
    return reply;
  }

  public static boolean validEmail(final String email) {
    return null != email && 254 >= email.length() && nativeValidEmail(email.getBytes(StandardCharsets.UTF_8));
  }

  public synchronized int requestCode(final String email, final byte[] idOperation) {
    return requestCode(email, idOperation, false);
  }

  public synchronized int requestResetCode(final String email, final byte[] idOperation) {
    return requestCode(email, idOperation, true);
  }

  private int requestCode(final String email, final byte[] idOperation, final boolean reset) {
    if (!validEmail(email)) {
      return INVALID;
    }
    return check(nativeRequestCode(handle, email.getBytes(StandardCharsets.UTF_8), idOperation, reset));
  }

  public synchronized byte[] getChallengeId() {
    return 0 == handle ? new byte[0] : nativeChallengeId(handle);
  }

  public synchronized long getResendAfterMs() {
    return 0 == handle ? 0 : nativeResendAfterMs(handle);
  }

  public synchronized int register(final String email, final String code, final byte[] idChallenge, final byte[] idOperation, final byte[] password) {
    return setPassword(email, code, idChallenge, idOperation, password, false);
  }

  public synchronized int resetPassword(final String email, final String code, final byte[] idChallenge, final byte[] idOperation, final byte[] password) {
    return setPassword(email, code, idChallenge, idOperation, password, true);
  }

  private int setPassword(
    final String email,
    final String code,
    final byte[] idChallenge,
    final byte[] idOperation,
    final byte[] password,
    final boolean reset
  ) {
    if (!validEmail(email) || null == code || 6 != code.length()) {
      return INVALID;
    }
    final byte[] digits = code.getBytes(StandardCharsets.UTF_8);
    try {
      return check(nativeSetPassword(handle, email.getBytes(StandardCharsets.UTF_8), digits, idChallenge, idOperation, password, reset));
    } finally {
      Arrays.fill(digits, (byte) 0);
    }
  }

  public synchronized int passwordLogin(final String email, final byte[] password) {
    if (!validEmail(email)) {
      return INVALID;
    }
    return check(nativePasswordLogin(handle, email.getBytes(StandardCharsets.UTF_8), password));
  }

  public synchronized int setDeviceSecret(final byte[] secret) {
    if (null == secret || 32 != secret.length) {
      return INVALID;
    }
    return check(nativeSetDeviceSecret(handle, secret));
  }

  public synchronized int resume(final byte[] tokenAccess) {
    return check(nativeResume(handle, tokenAccess));
  }

  public synchronized int refresh(final byte[] tokenRefresh, final byte[] idOperation) {
    return check(nativeRefresh(handle, tokenRefresh, idOperation));
  }

  public synchronized boolean supportsProfiles() {
    return 0 != handle && nativeSupportsProfiles(handle);
  }

  public synchronized String getAccountEmail() {
    final byte[] value = 0 == handle ? null : nativeAccountEmail(handle);
    return null == value ? "" : new String(value, StandardCharsets.UTF_8);
  }

  public synchronized int findUser(final String query) {
    return check(nativeFindUser(handle, query.getBytes(StandardCharsets.UTF_8)));
  }

  // Null preserves a field. An empty array explicitly clears the avatar, bio or gender.
  public synchronized int updateProfile(final byte[] idOperation, final String nickname, final byte[] avatar, final String bio, final String gender) {
    if ((null == nickname && null == avatar && null == bio && null == gender) || (null != avatar && MAX_AVATAR_BYTES < avatar.length)) {
      return INVALID;
    }
    if (null != nickname && (nickname.isEmpty() || 32 < nickname.codePointCount(0, nickname.length()) || !StandardCharsets.UTF_8.newEncoder().canEncode(nickname))) {
      return INVALID;
    }
    if (null != bio && (140 < bio.codePointCount(0, bio.length()) || !StandardCharsets.UTF_8.newEncoder().canEncode(bio))) {
      return INVALID;
    }
    if (null != gender && (32 < gender.codePointCount(0, gender.length()) || !StandardCharsets.UTF_8.newEncoder().canEncode(gender))) {
      return INVALID;
    }
    return check(nativeUpdateProfile(handle, idOperation, null == nickname ? null : nickname.getBytes(StandardCharsets.UTF_8),
      avatar, null == bio ? null : bio.getBytes(StandardCharsets.UTF_8), null == gender ? null : gender.getBytes(StandardCharsets.UTF_8)));
  }

  public synchronized Profile getProfile() {
    return 0 == handle ? null : nativeProfile(handle);
  }

  public synchronized byte[] downloadAvatar(final Profile profile) {
    if (null == profile || !profile.hasAvatar() || MAX_AVATAR_BYTES < profile.sizeBytes) {
      statusDownload = INVALID;
      return null;
    }
    final byte[] data = new byte[profile.sizeBytes];
    statusDownload = check(nativeDownload(handle, 0, 0, profile.id, profile.idAvatar, profile.sha256, data));
    return OK == statusDownload ? data : null;
  }

  public synchronized int sendMedia(
    final int peer,
    final byte[] idClientMessage,
    final byte[] data,
    final String mimeType,
    final int width,
    final int height,
    final long durationMs
  ) {
    if (null == data || 0 == data.length || MAX_MEDIA_BYTES < data.length || null == mimeType || 32 < mimeType.length()) {
      return INVALID;
    }
    return check(nativeSendMedia(handle, peer, idClientMessage, data, mimeType.getBytes(StandardCharsets.UTF_8), width, height, durationMs));
  }

  // Download uses the original message key on every chunk. Publish only bytes verified against the full digest.
  public synchronized byte[] download(final int peer, final Message message) {
    if (null == message || (!message.isImage() && !message.isAudio() && !message.isVideo()) ||
      0 >= message.sizeBytes || MAX_MEDIA_BYTES < message.sizeBytes) {
      statusDownload = INVALID;
      return null;
    }
    final byte[] data = new byte[(int) message.sizeBytes];
    statusDownload = check(nativeDownload(handle, peer, message.id, 0, message.idFile, message.sha256, data));
    return OK == statusDownload ? data : null;
  }

  public synchronized int getDownloadStatus() {
    return statusDownload;
  }

  // Teardown only. Latch cancellation until the next open so a queued transfer cannot start during logout.
  public void cancelTransfer() {
    synchronized (lockSignal) {
      if (0 != handle) {
        nativeCancelTransfer(handle);
      }
    }
  }

  public synchronized int configureDelivery(final String directory) {
    if (null == directory || directory.isEmpty()) {
      return INVALID;
    }
    return check(nativeConfigureDelivery(handle, directory.getBytes(StandardCharsets.UTF_8)));
  }

  public synchronized DeliveryReply deliveries() {
    final DeliveryReply reply = new DeliveryReply();
    reply.status = check(nativeDeliveries(handle, reply));
    return reply;
  }

  public synchronized int acknowledgeDelivery(final byte[] operation) {
    if (null == operation || 16 != operation.length) {
      return INVALID;
    }
    return check(nativeAcknowledgeDelivery(handle, operation));
  }

  public synchronized int poll() {
    return check(nativePoll(handle));
  }

  // A wake returns an empty batch. Idle timeouts and gaps use GetUpdates from the last committed sequence.
  public synchronized int awaitUpdates(final int timeoutMs) {
    return check(nativeAwaitUpdates(handle, timeoutMs));
  }

  public void wake() {
    synchronized (lockSignal) {
      if (0 == handle) {
        wakePending = true;
      } else {
        nativeWake(handle);
      }
    }
  }

  public synchronized int logout() {
    try {
      return nativeLogout(handle);
    } finally {
      close();
    }
  }

  public synchronized int getUserId() {
    return 0 == handle ? 0 : nativeUserId(handle);
  }

  // Only login and refresh issue new tokens. A fresh connection resumed with stored tokens returns empty arrays.
  public synchronized byte[] getAccessToken() {
    return 0 == handle ? new byte[0] : nativeToken(handle, false);
  }

  public synchronized byte[] getRefreshToken() {
    return 0 == handle ? new byte[0] : nativeToken(handle, true);
  }

  public synchronized byte[] getDeviceSecret() {
    return 0 == handle ? new byte[0] : nativeDeviceSecret(handle);
  }

  public synchronized boolean takeGroupChange() {
    return 0 != handle && nativeTakeGroupChange(handle);
  }

  @Override
  public synchronized void close() {
    final long previous;
    synchronized (lockSignal) {
      previous = handle;
      handle = 0;
    }
    if (0 != previous) {
      nativeClose(previous);
    }
  }

  private static native int nativeOpen(final long[] connection, final byte[] ip, final int port, final byte[] pemCA, final byte[] idDevice);
  private static native boolean nativeValidEmail(final byte[] address);
  private static native boolean nativeTakeInboxChange(final long handle);
  private static native long[] nativeTakeProfileChanges(final long handle);
  private static native int nativeDialogs(
    final long handle, final int room, final long revision, final byte[] draft, final int mask, final int flags, final long hiddenThrough, final DialogReply reply
  );
  private static native int nativeDirect(
    final long handle, final int method, final int peer, final byte[] operation, final byte[] text,
    final byte[] cursor, final long[] ids, final boolean everyone, final long around, final long after, final DirectReply reply
  );
  private static native int nativeContacts(final long handle, final int method, final long id, final byte[] operation, final boolean accept, final ContactReply reply);
  private static native int nativeGroup(
    final long handle,
    final int method,
    final int id,
    final byte[] operation,
    final byte[] text,
    final byte[] cursor,
    final byte[] description,
    final byte[] avatar,
    final long around,
    final long after,
    final int policy,
    final boolean changeAvatar,
    final long application,
    final boolean accept,
    final long[] readIds,
    final GroupReply reply
  );
  private static native int nativeRequestCode(final long handle, final byte[] address, final byte[] idOperation, final boolean reset);
  private static native byte[] nativeChallengeId(final long handle);
  private static native long nativeResendAfterMs(final long handle);
  private static native int nativeSetPassword(
    final long handle,
    final byte[] address,
    final byte[] code,
    final byte[] idChallenge,
    final byte[] idOperation,
    final byte[] password,
    final boolean reset
  );
  private static native int nativePasswordLogin(final long handle, final byte[] address, final byte[] password);
  private static native int nativeSetDeviceSecret(final long handle, final byte[] secret);
  private static native byte[] nativeDeviceSecret(final long handle);
  private static native int nativeResume(final long handle, final byte[] tokenAccess);
  private static native int nativeRefresh(final long handle, final byte[] tokenRefresh, final byte[] idOperation);
  private static native boolean nativeSupportsProfiles(final long handle);
  private static native byte[] nativeAccountEmail(final long handle);
  private static native int nativeFindUser(final long handle, final byte[] query);
  private static native int nativeUpdateProfile(final long handle, final byte[] idOperation, final byte[] nickname, final byte[] avatar, final byte[] bio, final byte[] gender);
  private static native Profile nativeProfile(final long handle);
  private static native int nativeSendMedia(
    final long handle,
    final int peer,
    final byte[] idClientMessage,
    final byte[] data,
    final byte[] mimeType,
    final int width,
    final int height,
    final long durationMs
  );
  private static native int nativeDownload(
    final long handle,
    final int peer,
    final long idMessage,
    final int idUser,
    final byte[] idFile,
    final byte[] sha256,
    final byte[] data
  );
  private static native void nativeCancelTransfer(final long handle);
  private static native int nativeConfigureDelivery(final long handle, final byte[] directory);
  private static native int nativeDeliveries(final long handle, final DeliveryReply output);
  private static native int nativeAcknowledgeDelivery(final long handle, final byte[] operation);
  private static native int nativePoll(final long handle);
  private static native int nativeAwaitUpdates(final long handle, final int timeoutMs);
  private static native void nativeWake(final long handle);
  private static native int nativeLogout(final long handle);
  private static native int nativeUserId(final long handle);
  private static native byte[] nativeToken(final long handle, final boolean refresh);
  private static native boolean nativeTakeGroupChange(final long handle);
  private static native void nativeClose(final long handle);
}
