package com.roy.android.ripple.core;

import com.roy.android.ripple.core.sqlite.SQLiteCursor;
import com.roy.android.ripple.core.sqlite.SQLiteDatabase;
import com.roy.android.ripple.core.sqlite.SQLiteException;
import com.roy.android.ripple.core.sqlite.SQLiteStatement;
import java.util.Arrays;

// Exercise the same Java declarations against the Rust JNI library with checked JNI enabled.
public final class BridgeTest {
  private static void require(final boolean condition) {
    if (!condition) {
      throw new AssertionError();
    }
  }

  private static void checkDatabase() {
    final String text = "Ripple\u0000\u6d9f\u97f3\ud83c\udf0a";
    final byte[] blob = {0, 17, -1, 0};
    try (final SQLiteDatabase db = SQLiteDatabase.open(":memory:")) {
      db.execute("CREATE TABLE sample (id INTEGER, value REAL, title TEXT, media BLOB, missing BLOB, empty BLOB)");
      db.execute("INSERT INTO sample VALUES (?, ?, ?, ?, ?, ?)", Long.MAX_VALUE, 1.25, text, blob, null, new byte[0]);
      try (
        final SQLiteStatement query = db.compile("SELECT * FROM sample WHERE title = ?");
        final SQLiteCursor cursor = query.query(text)
      ) {
        require(cursor.next() && 6 == cursor.getCount());
        require(Long.MAX_VALUE == cursor.getInt64(0) && 1.25 == cursor.getDouble(1));
        require(text.equals(cursor.getString(2)) && Arrays.equals(blob, cursor.getBlob(3)));
        require(cursor.columnIsNull(4) && 0 == cursor.getBlob(5).length);
        require(!cursor.next());
      }
      try {
        db.execute("DELETE FROM no_such_table");
        throw new AssertionError();
      } catch (final Throwable x) {
        require(x instanceof SQLiteException && 1 == ((SQLiteException) x).code);
      }
    }
  }

  public static void main(final String[] args) {
    System.load(args[0]);
    require(RippleCore.INVALID_INPUT == RippleCore.probe(null, 0, null, null));
    require(!RippleCore.verifyDebugPassword(null));
    require(!RippleCore.verifyDebugPassword(new byte[7]));
    require(!RippleCore.verifyDebugPassword(new byte[6]));
    checkDatabase();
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
      require(RippleClient.INVALID == client.configureDelivery(""));
      require(RippleClient.IO_ERROR == client.configureDelivery("test-directory"));
      require(RippleClient.IO_ERROR == client.deliveries().status);
      require(RippleClient.INVALID == client.acknowledgeDelivery(empty));
      require(RippleClient.IO_ERROR == client.acknowledgeDelivery(new byte[16]));
      require(RippleClient.IO_ERROR == client.poll());
      require(RippleClient.IO_ERROR == client.awaitUpdates(1));
      require(RippleClient.IO_ERROR == client.watchCalls(true));
      require(-RippleClient.IO_ERROR == client.startCall(empty, 17, 1));
      require(-RippleClient.IO_ERROR == client.changeCall(empty, empty, 2));
      require(RippleClient.IO_ERROR == client.sendSignal(empty, 1L, 3, "v=0", "", -1));
      require(null == client.takeCallEvent());
      require(null == client.takeProfileChanges());
      require(null == client.takeChatActions());
      require(RippleClient.IO_ERROR == client.setChatAction(10001, RippleClient.ChatAction.TYPING));
      require(RippleClient.INVALID == client.setChatAction(1, RippleClient.ChatAction.TYPING));
      require(RippleClient.INVALID == client.setChatAction(10001, RippleClient.ChatAction.THINKING));
      final byte[] operation = new byte[16];
      final String address = "member@example.test";
      require(RippleClient.INVALID == client.requestResetCode("bad address", operation));
      require(RippleClient.INVALID == client.resetPassword(address, "123", operation, operation, empty));
      require(RippleClient.IO_ERROR == client.requestCode(address, operation));
      require(RippleClient.IO_ERROR == client.requestResetCode(address, operation));
      require(RippleClient.IO_ERROR == client.register(address, "012345", operation, operation, empty));
      require(RippleClient.IO_ERROR == client.resetPassword(address, "012345", operation, operation, empty));
      require(RippleClient.INVALID == client.updateProfile(operation, null, null, null, null));
      require(RippleClient.INVALID == client.updateProfile(operation, null, null, null, "\ud800"));
      require(RippleClient.INVALID == client.updateProfile(operation, null, null, null, "🌊".repeat(33)));
      // A valid patch reaches the disconnected handle, including an explicit clear.
      require(RippleClient.IO_ERROR == client.updateProfile(operation, null, null, null, ""));
      require(RippleClient.IO_ERROR == client.updateProfile(operation, null, null, null, "🌊".repeat(32)));
      require(null == client.takeCallIce(new byte[16]));
      require(1f == RippleCore.micLevel(new byte[] {0, -128}, 1));
      require(0f == RippleCore.micLevel(new byte[] {0, -128}, 2));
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
