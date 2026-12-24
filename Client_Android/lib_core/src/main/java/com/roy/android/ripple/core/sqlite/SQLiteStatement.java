package com.roy.android.ripple.core.sqlite;

import java.io.Closeable;

public final class SQLiteStatement implements Closeable {
  private final SQLiteDatabase database;
  private long handle;

  SQLiteStatement(final SQLiteDatabase database, final long handleDatabase, final String sql) {
    this.database = database;
    this.handle = nativePrepare(handleDatabase, sql);
  }

  long handle() {
    database.checkOwner();
    if (0 == handle) {
      throw new IllegalStateException("Statement closed");
    }
    return handle;
  }

  public void reset() {
    nativeReset(handle());
  }

  public void bindNull(final int index) {
    nativeBindNull(handle(), index);
  }

  public void bindInt32(final int index, final int value) {
    bindInt64(index, value);
  }

  public void bindInt64(final int index, final long value) {
    nativeBindLong(handle(), index, value);
  }

  public void bindDouble(final int index, final double value) {
    nativeBindDouble(handle(), index, value);
  }

  public void bindString(final int index, final String value) {
    if (null == value) {
      bindNull(index);
    } else {
      nativeBindString(handle(), index, value);
    }
  }

  public void bindBlob(final int index, final byte[] value) {
    if (null == value) {
      bindNull(index);
    } else {
      nativeBindBlob(handle(), index, value);
    }
  }

  public SQLiteStatement bind(final Object... values) {
    final int length = null == values ? 0 : values.length;
    if (length != nativeParameterCount(handle())) {
      throw new IllegalArgumentException("Unexpected SQL parameter count");
    }
    reset();
    for (int index = 0; index < length; ++index) {
      final Object value = values[index];
      final int slot = index + 1;
      if (null == value) {
        bindNull(slot);
      } else if (value instanceof Boolean) {
        bindInt32(slot, (Boolean) value ? 1 : 0);
      } else if (value instanceof Float || value instanceof Double) {
        bindDouble(slot, ((Number) value).doubleValue());
      } else if (value instanceof Number) {
        bindInt64(slot, ((Number) value).longValue());
      } else if (value instanceof String) {
        bindString(slot, (String) value);
      } else if (value instanceof byte[]) {
        bindBlob(slot, (byte[]) value);
      } else {
        throw new IllegalArgumentException("Unsupported SQLite type");
      }
    }
    return this;
  }

  public boolean step() {
    return nativeStep(handle());
  }

  public void stepThis() {
    if (step()) {
      throw new IllegalStateException("Query requires a cursor");
    }
  }

  public SQLiteCursor query(final Object... values) {
    return new SQLiteCursor(bind(values));
  }

  @Override
  public void close() {
    if (0 != handle) {
      nativeFinalize(handle());
      handle = 0;
      database.release(this);
    }
  }

  public void dispose() {
    close();
  }

  private static native long nativePrepare(final long handle, final String sql);

  private static native void nativeFinalize(final long handle);

  private static native void nativeReset(final long handle);

  private static native int nativeParameterCount(final long handle);

  private static native void nativeBindNull(final long handle, final int index);

  private static native void nativeBindLong(final long handle, final int index, final long value);

  private static native void nativeBindDouble(final long handle, final int index, final double value);

  private static native void nativeBindString(final long handle, final int index, final String value);

  private static native void nativeBindBlob(final long handle, final int index, final byte[] value);

  private static native boolean nativeStep(final long handle);
}
