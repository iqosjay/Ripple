package com.roy.android.ripple.core.sqlite;

import java.io.Closeable;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.function.Function;

public final class SQLiteDatabase implements Closeable {
  private static final String PRAGMA_USER_VERSION = "PRAGMA user_version";

  private final Thread owner = Thread.currentThread();
  private final Set<SQLiteStatement> statements = new HashSet<>();
  private long handle;

  private SQLiteDatabase(final long handle) {
    this.handle = handle;
  }

  public static SQLiteDatabase open(final String filename) {
    if (null == filename || filename.isEmpty() || 0 <= filename.indexOf('\0')) {
      throw new IllegalArgumentException("Invalid SQLite filename");
    }
    final byte[] path = (filename + '\0').getBytes(StandardCharsets.UTF_8);
    return new SQLiteDatabase(nativeOpen(path));
  }

  void checkOwner() {
    if (owner != Thread.currentThread()) {
      throw new IllegalStateException("SQLite connection belongs to another thread");
    }
    if (0 == handle) {
      throw new IllegalStateException("Database closed");
    }
  }

  void release(final SQLiteStatement statement) {
    statements.remove(statement);
  }

  public SQLiteStatement compile(final String sql) {
    checkOwner();
    if (null == sql || sql.isEmpty()) {
      throw new IllegalArgumentException("Empty SQL");
    }
    final SQLiteStatement statement = new SQLiteStatement(this, handle, sql);
    statements.add(statement);
    return statement;
  }

  public void execute(final String sql, final Object... values) {
    try (final SQLiteStatement statement = compile(sql)) {
      statement.bind(values).stepThis();
    }
  }

  public <T> List<T> query(final String sql, final Function<SQLiteCursor, T> mapper) {
    return query(sql, new Object[0], mapper);
  }

  public <T> List<T> query(final String sql, final Object[] args, final Function<SQLiteCursor, T> mapper) {
    final List<T> result = new ArrayList<>();
    try (
      final SQLiteStatement statement = compile(sql);
      final SQLiteCursor cursor = statement.query(args)
    ) {
      while (cursor.next()) {
        result.add(mapper.apply(cursor));
      }
    }
    return result;
  }

  public boolean hasTable(final String name) {
    return !query("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", new Object[]{name}, (final SQLiteCursor cursor) -> true).isEmpty();
  }

  public int getVersion() {
    return query(PRAGMA_USER_VERSION, (final SQLiteCursor cursor) -> cursor.getInt32(0)).get(0);
  }

  public void setVersion(final int version) {
    if (0 > version) {
      throw new IllegalArgumentException("Invalid version");
    }
    execute(PRAGMA_USER_VERSION + "=" + version);
  }

  public void beginTransaction() {
    execute("BEGIN IMMEDIATE");
  }

  public void commitTransaction() {
    execute("COMMIT");
  }

  public void rollbackTransaction() {
    execute("ROLLBACK");
  }

  public void transaction(final Runnable block) {
    beginTransaction();
    try {
      block.run();
      commitTransaction();
    } catch (final Throwable x) {
      rollbackAfter(x);
      throw x;
    }
  }

  private void rollbackAfter(final Throwable failure) {
    try {
      rollbackTransaction();
    } catch (final Throwable x) {
      failure.addSuppressed(x);
    }
  }

  @Override
  public void close() {
    if (0 == handle) {
      return;
    }
    checkOwner();
    for (final SQLiteStatement statement : new ArrayList<>(statements)) {
      statement.close();
    }
    nativeClose(handle);
    handle = 0;
  }

  private static native long nativeOpen(final byte[] path);

  private static native void nativeClose(final long handle);
}
