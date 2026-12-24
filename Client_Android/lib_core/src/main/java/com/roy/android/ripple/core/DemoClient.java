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

  static {
    System.loadLibrary("ripple");
  }

  public static final class Message {
    public final long id;
    public final long time;
    public final int sender;
    public final String text;

    private Message(final long id, final long time, final int sender, final byte[] text) {
      this.id = id;
      this.time = time;
      this.sender = sender;
      this.text = new String(text, StandardCharsets.UTF_8);
    }
  }

  // Publish and detach under a separate lock so UI signals never wait for a blocking network call.
  private final Object lockSignal = new Object();
  private boolean wakePending;
  private long handle;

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

  public synchronized int requestCode(final int idUser) {
    return check(nativeRequestCode(handle, idUser));
  }

  public synchronized int login(final String code) {
    if (null == code || 6 != code.length()) {
      return INVALID_CODE;
    }
    return check(nativeLogin(handle, code.getBytes(StandardCharsets.UTF_8)));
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

  public synchronized int poll(final long after) {
    return check(nativePoll(handle, after));
  }

  // A wake returns an empty page. Idle timeouts and gaps use GetUpdates from the last committed sequence.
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

  public synchronized Message[] getMessages() {
    return 0 == handle ? new Message[0] : nativeMessages(handle);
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
  private static native int nativeRequestCode(final long handle, final int idUser);
  private static native int nativeLogin(final long handle, final byte[] code);
  private static native int nativeResume(final long handle, final byte[] tokenAccess);
  private static native int nativeRefresh(final long handle, final byte[] tokenRefresh, final byte[] idOperation);
  private static native int nativeSend(final long handle, final byte[] idClientMessage, final byte[] text);
  private static native int nativePoll(final long handle, final long after);
  private static native int nativeAwaitUpdates(final long handle, final long after, final int timeoutMs);
  private static native void nativeWake(final long handle);
  private static native int nativeLogout(final long handle);
  private static native int nativeUserId(final long handle);
  private static native byte[] nativeToken(final long handle, final boolean refresh);
  private static native Message[] nativeMessages(final long handle);
  private static native boolean nativeHasMore(final long handle);
  private static native void nativeClose(final long handle);
}
