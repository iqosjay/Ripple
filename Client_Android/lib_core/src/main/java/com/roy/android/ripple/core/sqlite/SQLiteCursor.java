package com.roy.android.ripple.core.sqlite;

import java.io.Closeable;

public final class SQLiteCursor implements Closeable {
  public static final int TYPE_INT = 1;
  public static final int TYPE_FLOAT = 2;
  public static final int TYPE_STRING = 3;
  public static final int TYPE_BYTE_ARRAY = 4;
  public static final int TYPE_NULL = 5;

  private final SQLiteStatement statement;
  private final int count;
  private boolean atRow;
  private boolean done;

  SQLiteCursor(final SQLiteStatement statement) {
    this.statement = statement;
    count = nativeCount(statement.handle());
  }

  public boolean next() {
    atRow = !done && statement.step();
    done = !atRow;
    return atRow;
  }

  public int getCount() {
    return count;
  }

  private long column(final int index) {
    if (!atRow) {
      throw new IllegalStateException("Cursor is not on a row");
    }
    if (0 > index || count <= index) {
      throw new IndexOutOfBoundsException("Invalid column");
    }
    return statement.handle();
  }

  public int getType(final int index) {
    return nativeType(column(index), index);
  }

  public boolean columnIsNull(final int index) {
    return TYPE_NULL == getType(index);
  }

  public int getInt32(final int index) {
    return (int) getInt64(index);
  }

  public long getInt64(final int index) {
    return nativeLong(column(index), index);
  }

  public double getDouble(final int index) {
    return nativeDouble(column(index), index);
  }

  public String getString(final int index) {
    return nativeString(column(index), index);
  }

  public byte[] getBlob(final int index) {
    return nativeBlob(column(index), index);
  }

  @Override
  public void close() {
    atRow = false;
    done = true;
    statement.close();
  }

  public void dispose() {
    close();
  }

  private static native int nativeCount(final long handle);

  private static native int nativeType(final long handle, final int index);

  private static native long nativeLong(final long handle, final int index);

  private static native double nativeDouble(final long handle, final int index);

  private static native String nativeString(final long handle, final int index);

  private static native byte[] nativeBlob(final long handle, final int index);
}
