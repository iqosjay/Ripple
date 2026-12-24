#include "jni_sqlite.h"

#include <sqlite3.h>

namespace {

constexpr int kOpenFlags = SQLITE_OPEN_CREATE | SQLITE_OPEN_READWRITE | SQLITE_OPEN_FULLMUTEX | SQLITE_OPEN_NOFOLLOW;
constexpr int kBusyTimeoutMs = 5000;

void fail(JNIEnv* env, sqlite3* db) {
  if (!env->ExceptionCheck()) {
    const auto type = env->FindClass("com/roy/android/ripple/core/sqlite/SQLiteException");
    if (nullptr == type) {
      return;
    }
    // Pass only the primary error code. Neither SQL text nor filesystem paths belong in logs.
    const auto constructor = env->GetMethodID(type, "<init>", "(I)V");
    if (nullptr != constructor) {
      const auto code = nullptr == db ? SQLITE_MISUSE : sqlite3_errcode(db);
      const auto error = static_cast<jthrowable>(env->NewObject(type, constructor, static_cast<jint>(code)));
      if (nullptr != error) {
        env->Throw(error);
      }
    }
  }
}

sqlite3_stmt* statement(JNIEnv* env, jlong handle) {
  auto* stmt = reinterpret_cast<sqlite3_stmt*>(handle);
  if (nullptr == stmt) {
    fail(env, nullptr);
  }
  return stmt;
}

void check(JNIEnv* env, sqlite3_stmt* stmt, int code) {
  if (SQLITE_OK != code) {
    fail(env, sqlite3_db_handle(stmt));
  }
}

} // namespace

FXN_SQLITE_DATABASE(jlong, nativeOpen, jbyteArray path) {
  auto* filename = env->GetByteArrayElements(path, nullptr);
  if (nullptr == filename) {
    return 0;
  }
  sqlite3* db = nullptr;
  const int code = sqlite3_open_v2(reinterpret_cast<const char*>(filename), &db, kOpenFlags, nullptr);
  env->ReleaseByteArrayElements(path, filename, JNI_ABORT);
  if (SQLITE_OK != code) {
    fail(env, db);
    sqlite3_close_v2(db);
    return 0;
  }
  sqlite3_busy_timeout(db, kBusyTimeoutMs);
  sqlite3_db_config(db, SQLITE_DBCONFIG_DEFENSIVE, 1, nullptr);
  sqlite3_db_config(db, SQLITE_DBCONFIG_TRUSTED_SCHEMA, 0, nullptr);
  return reinterpret_cast<jlong>(db);
}

FXN_SQLITE_DATABASE(void, nativeClose, jlong handle) {
  auto* db = reinterpret_cast<sqlite3*>(handle);
  if (SQLITE_OK != sqlite3_close(db)) {
    fail(env, db);
  }
}

FXN_SQLITE_STATEMENT(jlong, nativePrepare, jlong handle, jstring sql) {
  auto* db = reinterpret_cast<sqlite3*>(handle);
  if (nullptr == db) {
    fail(env, db);
    return 0;
  }
  const auto* text = env->GetStringChars(sql, nullptr);
  if (nullptr == text) {
    return 0;
  }
  sqlite3_stmt* stmt = nullptr;
  const int code = sqlite3_prepare16_v2(db, text, env->GetStringLength(sql) * 2, &stmt, nullptr);
  env->ReleaseStringChars(sql, text);
  if (SQLITE_OK != code || nullptr == stmt) {
    fail(env, db);
    return 0;
  }
  return reinterpret_cast<jlong>(stmt);
}

FXN_SQLITE_STATEMENT(void, nativeFinalize, jlong handle) {
  sqlite3_finalize(reinterpret_cast<sqlite3_stmt*>(handle));
}

FXN_SQLITE_STATEMENT(void, nativeReset, jlong handle) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    sqlite3_reset(stmt);
    check(env, stmt, sqlite3_clear_bindings(stmt));
  }
}

FXN_SQLITE_STATEMENT(jint, nativeParameterCount, jlong handle) {
  auto* stmt = statement(env, handle);
  return nullptr == stmt ? 0 : sqlite3_bind_parameter_count(stmt);
}

FXN_SQLITE_STATEMENT(void, nativeBindNull, jlong handle, jint index) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    check(env, stmt, sqlite3_bind_null(stmt, index));
  }
}

FXN_SQLITE_STATEMENT(void, nativeBindLong, jlong handle, jint index, jlong value) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    check(env, stmt, sqlite3_bind_int64(stmt, index, value));
  }
}

FXN_SQLITE_STATEMENT(void, nativeBindDouble, jlong handle, jint index, jdouble value) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    check(env, stmt, sqlite3_bind_double(stmt, index, value));
  }
}

FXN_SQLITE_STATEMENT(void, nativeBindString, jlong handle, jint index, jstring value) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    const auto* text = env->GetStringChars(value, nullptr);
    if (nullptr != text) {
      const int code = sqlite3_bind_text16(stmt, index, text, env->GetStringLength(value) * 2, SQLITE_TRANSIENT);
      env->ReleaseStringChars(value, text);
      check(env, stmt, code);
    }
  }
}

FXN_SQLITE_STATEMENT(void, nativeBindBlob, jlong handle, jint index, jbyteArray value) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    const jsize length = env->GetArrayLength(value);
    if (0 == length) {
      check(env, stmt, sqlite3_bind_zeroblob(stmt, index, 0));
      return;
    }
    auto* bytes = env->GetByteArrayElements(value, nullptr);
    if (nullptr != bytes) {
      const int code = sqlite3_bind_blob(stmt, index, bytes, length, SQLITE_TRANSIENT);
      env->ReleaseByteArrayElements(value, bytes, JNI_ABORT);
      check(env, stmt, code);
    }
  }
}

FXN_SQLITE_STATEMENT(jboolean, nativeStep, jlong handle) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    const int code = sqlite3_step(stmt);
    if (SQLITE_ROW == code) {
      return JNI_TRUE;
    }
    if (SQLITE_DONE != code) {
      fail(env, sqlite3_db_handle(stmt));
    }
  }
  return JNI_FALSE;
}

FXN_SQLITE_CURSOR(jint, nativeCount, jlong handle) {
  auto* stmt = statement(env, handle);
  return nullptr == stmt ? 0 : sqlite3_column_count(stmt);
}

FXN_SQLITE_CURSOR(jint, nativeType, jlong handle, jint index) {
  auto* stmt = statement(env, handle);
  return nullptr == stmt ? 0 : sqlite3_column_type(stmt, index);
}

FXN_SQLITE_CURSOR(jlong, nativeLong, jlong handle, jint index) {
  auto* stmt = statement(env, handle);
  return nullptr == stmt ? 0 : sqlite3_column_int64(stmt, index);
}

FXN_SQLITE_CURSOR(jdouble, nativeDouble, jlong handle, jint index) {
  auto* stmt = statement(env, handle);
  return nullptr == stmt ? 0.0 : sqlite3_column_double(stmt, index);
}

FXN_SQLITE_CURSOR(jstring, nativeString, jlong handle, jint index) {
  if (auto* stmt = statement(env, handle); nullptr != stmt) {
    const auto* text = static_cast<const jchar*>(sqlite3_column_text16(stmt, index));
    if (nullptr != text) {
      return env->NewString(text, sqlite3_column_bytes16(stmt, index) / 2);
    }
  }
  return nullptr;
}

FXN_SQLITE_CURSOR(jbyteArray, nativeBlob, jlong handle, jint index) {
  auto* stmt = statement(env, handle);
  if (nullptr == stmt || SQLITE_NULL == sqlite3_column_type(stmt, index)) {
    return nullptr;
  }
  const auto* bytes = static_cast<const jbyte*>(sqlite3_column_blob(stmt, index));
  const int length = sqlite3_column_bytes(stmt, index);
  const auto array = env->NewByteArray(length);
  if (nullptr != array && nullptr != bytes && 0 < length) {
    env->SetByteArrayRegion(array, 0, length, bytes);
  }
  return array;
}
