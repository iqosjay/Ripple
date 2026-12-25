package com.roy.android.ripple.core;

import java.nio.charset.StandardCharsets;

// Blocking calls, including close(), belong on the same worker. Reopen after a transport failure.
public final class DemoClient implements AutoCloseable {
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
  public static final int MAX_MEDIA_BYTES = 16 * 1024 * 1024;
  public static final int MAX_AVATAR_BYTES = 1024 * 1024;
  public static final int MAX_MESSAGE_IDS = 256;

  public static final class Profile {
    public final int id;
    public final String nickname;
    public final long revision;
    private final byte[] idAvatar;
    private final byte[] sha256;
    private final int sizeBytes;

    public Profile(final int id, final byte[] nickname, final long revision, final byte[] idAvatar, final byte[] sha256, final int sizeBytes) {
      this.id = id;
      this.nickname = new String(nickname, StandardCharsets.UTF_8);
      this.revision = revision;
      this.idAvatar = idAvatar.clone();
      this.sha256 = sha256.clone();
      this.sizeBytes = sizeBytes;
    }

    public byte[] getIdAvatar() {
      return idAvatar.clone();
    }

    public boolean hasAvatar() {
      return 0 < sizeBytes;
    }
  }

  public static final class Message {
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
    }

    // In a private conversation this is the state of the sole recipient.
    public boolean isRead() {
      return read;
    }

    public Message asRead() {
      return read ? this : new Message(this);
    }

    public boolean sameAttachment(final Message other) {
      return null != other && id == other.id && 0 < idFile.length && java.util.Arrays.equals(idFile, other.idFile);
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

  // A suppressed event (or a delivery without a read) still consumes one sequence number.
  public static final class Update {
    public final long sequence;
    public final Message message;
    public final long readId;
    public final int readerId;
    private final long[] deletedIds;

    public Update(final long sequence, final Message message, final long readId, final int readerId, final long[] deletedIds) {
      if (0 >= sequence || 0 > readId || 0 > readerId || (0 == readId) != (0 == readerId) || (null != message && 0 != readId) ||
        (null != deletedIds && (null != message || 0 != readId || 0 == deletedIds.length || MAX_MESSAGE_IDS < deletedIds.length))) {
        throw new IllegalArgumentException("Invalid sync event");
      }
      this.sequence = sequence;
      this.message = message;
      this.readId = readId;
      this.readerId = readerId;
      this.deletedIds = null == deletedIds ? null : deletedIds.clone();
    }

    public long[] getDeletedIds() {
      return null == deletedIds ? null : deletedIds.clone();
    }
  }

  // Publish and detach under a separate lock so UI signals never wait for a blocking network call.
  private final Object lockSignal = new Object();
  private boolean wakePending;
  private long handle;
  private int statusDownload = UNAVAILABLE;

  public DemoClient() {}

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

  public synchronized boolean takeInboxChange() {
    return 0 != handle && nativeTakeInboxChange(handle);
  }

  public synchronized DirectReply direct(
    final int method, final int peer, final byte[] operation, final String text, final byte[] cursor, final long[] ids, final boolean everyone
  ) {
    final DirectReply reply = new DirectReply();
    reply.status = check(nativeDirect(handle, method, peer, operation, text.getBytes(StandardCharsets.UTF_8), cursor, ids, everyone, reply));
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
    final byte[] avatar
  ) {
    final GroupReply reply = new GroupReply();
    reply.groupId = id;
    reply.status = check(nativeGroup(
      handle, method, id, operation, text.getBytes(StandardCharsets.UTF_8), cursor, description.getBytes(StandardCharsets.UTF_8), avatar, reply
    ));
    return reply;
  }

  public static boolean validEmail(final String email) {
    return null != email && 254 >= email.length() && nativeValidEmail(email.getBytes(StandardCharsets.UTF_8));
  }

  public synchronized int requestCode(final String email, final byte[] idOperation) {
    if (!validEmail(email)) {
      return INVALID;
    }
    return check(nativeRequestCode(handle, 0, email.getBytes(StandardCharsets.UTF_8), idOperation));
  }

  public synchronized int requestCode(final int idUser) {
    return check(nativeRequestCode(handle, idUser, null, null));
  }

  public synchronized byte[] getChallengeId() {
    return 0 == handle ? new byte[0] : nativeChallengeId(handle);
  }

  public synchronized long getResendAfterMs() {
    return 0 == handle ? 0 : nativeResendAfterMs(handle);
  }

  public synchronized int login(final String code) {
    if (null == code || 6 != code.length()) {
      return INVALID_CODE;
    }
    return check(nativeLogin(handle, code.getBytes(StandardCharsets.UTF_8)));
  }

  public synchronized int register(final String email, final String code, final byte[] idChallenge, final byte[] idOperation, final byte[] password) {
    if (!validEmail(email) || null == code || 6 != code.length()) {
      return INVALID;
    }
    return check(nativeRegister(handle, email.getBytes(StandardCharsets.UTF_8), code.getBytes(StandardCharsets.UTF_8), idChallenge, idOperation, password));
  }

  public synchronized int passwordLogin(final String email, final byte[] password) {
    if (!validEmail(email)) {
      return INVALID;
    }
    return check(nativePasswordLogin(handle, email.getBytes(StandardCharsets.UTF_8), password));
  }

  public synchronized int resume(final byte[] tokenAccess) {
    return check(nativeResume(handle, tokenAccess));
  }

  public synchronized int refresh(final byte[] tokenRefresh, final byte[] idOperation) {
    return check(nativeRefresh(handle, tokenRefresh, idOperation));
  }

  public synchronized int send(final byte[] idClientMessage, final String text) {
    if (null == text || 4096 < text.length() || !StandardCharsets.UTF_8.newEncoder().canEncode(text)) {
      return INVALID;
    }
    return check(nativeSend(handle, idClientMessage, text.getBytes(StandardCharsets.UTF_8)));
  }

  public synchronized boolean supportsProfiles() {
    return 0 != handle && nativeSupportsProfiles(handle);
  }

  public synchronized int findUser(final int idUser) {
    return check(nativeFindUser(handle, idUser));
  }

  // Null leaves a field unchanged. An empty avatar explicitly removes the current image.
  public synchronized int updateProfile(final byte[] idOperation, final String nickname, final byte[] avatar) {
    if ((null == nickname && null == avatar) || (null != avatar && MAX_AVATAR_BYTES < avatar.length)) {
      return INVALID;
    }
    if (null != nickname && (nickname.isEmpty() || 32 < nickname.codePointCount(0, nickname.length()) || !StandardCharsets.UTF_8.newEncoder().canEncode(nickname))) {
      return INVALID;
    }
    return check(nativeUpdateProfile(handle, idOperation, null == nickname ? null : nickname.getBytes(StandardCharsets.UTF_8), avatar));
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

  public synchronized int poll(final long after) {
    return check(nativePoll(handle, after));
  }

  public synchronized int reportRead(final long[] ids) {
    return check(nativeReportRead(handle, ids));
  }

  public synchronized int deleteMessages(final byte[] idOperation, final long[] ids, final boolean forEveryone) {
    return check(nativeDeleteMessages(handle, idOperation, ids, forEveryone));
  }

  public synchronized boolean supportsMessageEvents() {
    return 0 != handle && nativeSupportsMessageEvents(handle);
  }

  // A wake returns an empty batch. Idle timeouts and gaps use GetUpdates from the last committed sequence.
  public synchronized int awaitUpdates(final long after, final int timeoutMs) {
    return check(nativeAwaitUpdates(handle, after, timeoutMs));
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

  public synchronized Update[] getUpdates() {
    return 0 == handle ? new Update[0] : nativeUpdates(handle);
  }

  public synchronized boolean takeGroupChange() {
    return 0 != handle && nativeTakeGroupChange(handle);
  }

  public synchronized boolean hasMore() {
    return 0 != handle && nativeHasMore(handle);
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
  private static native int nativeDirect(
    final long handle, final int method, final int peer, final byte[] operation, final byte[] text,
    final byte[] cursor, final long[] ids, final boolean everyone, final DirectReply reply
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
    final GroupReply reply
  );
  private static native int nativeRequestCode(final long handle, final int idDemo, final byte[] address, final byte[] idOperation);
  private static native byte[] nativeChallengeId(final long handle);
  private static native long nativeResendAfterMs(final long handle);
  private static native int nativeLogin(final long handle, final byte[] code);
  private static native int nativeRegister(final long handle, final byte[] address, final byte[] code, final byte[] idChallenge, final byte[] idOperation, final byte[] password);
  private static native int nativePasswordLogin(final long handle, final byte[] address, final byte[] password);
  private static native int nativeResume(final long handle, final byte[] tokenAccess);
  private static native int nativeRefresh(final long handle, final byte[] tokenRefresh, final byte[] idOperation);
  private static native int nativeSend(final long handle, final byte[] idClientMessage, final byte[] text);
  private static native boolean nativeSupportsProfiles(final long handle);
  private static native int nativeFindUser(final long handle, final int idUser);
  private static native int nativeUpdateProfile(final long handle, final byte[] idOperation, final byte[] nickname, final byte[] avatar);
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
  private static native int nativePoll(final long handle, final long after);
  private static native int nativeAwaitUpdates(final long handle, final long after, final int timeoutMs);
  private static native void nativeWake(final long handle);
  private static native int nativeLogout(final long handle);
  private static native int nativeUserId(final long handle);
  private static native byte[] nativeToken(final long handle, final boolean refresh);
  private static native int nativeReportRead(final long handle, final long[] ids);
  private static native int nativeDeleteMessages(final long handle, final byte[] idOperation, final long[] ids, final boolean forEveryone);
  private static native boolean nativeSupportsMessageEvents(final long handle);
  private static native Update[] nativeUpdates(final long handle);
  private static native boolean nativeHasMore(final long handle);
  private static native boolean nativeTakeGroupChange(final long handle);
  private static native void nativeClose(final long handle);
}
