package com.roy.android.ripple.core.sqlite;

public final class SQLiteException extends RuntimeException {
  public static final int CORRUPT = 11;
  public static final int NOT_A_DATABASE = 26;
  public final int code;

  public SQLiteException(final int code) {
    super("SQLite error " + code);
    this.code = code;
  }
}
