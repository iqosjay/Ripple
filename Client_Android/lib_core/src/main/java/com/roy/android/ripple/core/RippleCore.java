package com.roy.android.ripple.core;

public final class RippleCore {
  public static final int OK = 0;
  public static final int INVALID_INPUT = 1;
  public static final int IO_ERROR = 2;
  public static final int TIMEOUT = 3;
  public static final int TLS_ERROR = 4;
  public static final int PROTOCOL_ERROR = 5;

  private RippleCore() {}

  public static native float micLevel(final byte[] pcm, final int channels);

  // Blocking. Only call from a worker thread. The probe never authenticates an account.
  public static native int probe(final String ip, final int port, final byte[] pemCA, final byte[] idDevice);

  // Pass six ASCII digits from a worker thread and clear the caller's array in a finally block.
  public static native boolean verifyDebugPassword(final byte[] input);
}
