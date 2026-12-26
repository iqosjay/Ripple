package com.roy.android.ripple.core;

// Exercise the C++ export signatures with the real Rust library and a host JDK.
public final class BridgeTest {
  private static void require(final boolean condition) {
    if (!condition) {
      throw new AssertionError();
    }
  }

  public static void main(final String[] args) {
    System.load(args[0]);
    try (final SessionController controller = new SessionController(SessionController.SAVED_ACCOUNT)) {
      require(SessionController.DIALOGS == controller.currentScreen());
      require(SessionController.RESUME == controller.onTransportReady());
      final long first = controller.getAttempt();
      require(SessionController.REFRESH == controller.onReply(first, SessionController.CREDENTIAL_REJECTED));
      require(SessionController.NONE == controller.onReply(first, SessionController.ACCEPTED));
      require(SessionController.RETRY_LATER == controller.onTransportLost());
      require(SessionController.REFRESH == controller.onTransportReady());
      require(SessionController.SYNCHRONIZE == controller.onReply(controller.getAttempt(), SessionController.ACCEPTED));
      require(SessionController.REFRESH == controller.onRevoked());
      require(SessionController.CLEAR_SESSION == controller.onLogout());
      require(SessionController.LOGIN == controller.currentScreen());
    }
    final byte[] empty = new byte[0];
    try (final RippleClient client = new RippleClient()) {
      require(RippleClient.validEmail("example+test@example.test"));
      require(!RippleClient.validEmail("A@B.C"));
      require(RippleClient.INVALID == client.open("127.0.0.1", 7444, empty, empty));
      require(RippleClient.IO_ERROR == client.awaitUpdates(0, 1));
      require(RippleClient.IO_ERROR == client.direct(DirectReply.LIST, 0, empty, "", empty, new long[0], false, 0, 0).status);
      require(RippleClient.IO_ERROR == client.group(GroupReply.LIST, 0, empty, "", empty, "", empty, 0, 0).status);
      require(RippleClient.IO_ERROR == client.contacts(ContactReply.LIST, 0, empty, false).status);
      require(RippleClient.IO_ERROR == client.dialogs(0, 0, null, 0, 0, DialogReply.KEEP_VISIBILITY).status);
      require(RippleClient.IO_ERROR == client.resume(empty));
      require(RippleClient.IO_ERROR == client.refresh(empty, empty));
      require(RippleClient.IO_ERROR == client.logout());
    }
    System.out.println("JNI bridge checks passed");
  }
}
