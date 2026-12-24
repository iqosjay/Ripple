package com.roy.android.ripple.core;

// Own this independently of the TLS connection so a pending refresh survives a reconnect.
public final class SessionController implements AutoCloseable {
  public static final int NO_ACCOUNT = 0;
  public static final int SAVED_ACCOUNT = 1;
  public static final int AUTHENTICATED = 2;

  public static final int LOGIN = 0;
  public static final int DIALOGS = 1;

  public static final int NONE = 0;
  public static final int RESUME = 1;
  public static final int REFRESH = 2;
  public static final int RETRY_LATER = 3;
  public static final int SYNCHRONIZE = 4;
  public static final int CLEAR_SESSION = 5;

  public static final int ACCEPTED = 0;
  public static final int CREDENTIAL_REJECTED = 1;
  public static final int TEMPORARY_FAILURE = 2;

  static {
    System.loadLibrary("ripple");
  }

  private long handle;

  public SessionController(final int initial) {
    if (NO_ACCOUNT > initial || AUTHENTICATED < initial) {
      throw new IllegalArgumentException();
    }
    handle = create(initial);
    if (0 == handle) {
      throw new OutOfMemoryError();
    }
  }

  public synchronized int currentScreen() {
    return 0 == handle ? LOGIN : screen(handle);
  }

  public synchronized long getAttempt() {
    return 0 == handle ? 0 : attempt(handle);
  }

  public synchronized int onTransportReady() {
    return 0 == handle ? NONE : ready(handle);
  }

  public synchronized int onTransportLost() {
    return 0 == handle ? NONE : lost(handle);
  }

  public synchronized int onRevoked() {
    return 0 == handle ? NONE : revoked(handle);
  }

  public synchronized int onReply(final long attempt, final int result) {
    if (ACCEPTED > result || TEMPORARY_FAILURE < result) {
      throw new IllegalArgumentException();
    }
    return 0 == handle ? NONE : reply(handle, attempt, result);
  }

  public synchronized int onLogout() {
    return 0 == handle ? NONE : logout(handle);
  }

  @Override
  public synchronized void close() {
    if (0 != handle) {
      destroy(handle);
      handle = 0;
    }
  }

  private static native long create(final int initial);
  private static native int screen(final long handle);
  private static native long attempt(final long handle);
  private static native int ready(final long handle);
  private static native int lost(final long handle);
  private static native int revoked(final long handle);
  private static native int reply(final long handle, final long attempt, final int result);
  private static native int logout(final long handle);
  private static native void destroy(final long handle);
}
