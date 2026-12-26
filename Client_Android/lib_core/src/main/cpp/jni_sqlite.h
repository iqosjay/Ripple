#pragma once

#include <jni.h>

#define FXN_SQLITE_DATABASE(RETURN_TYPE, FXN_NAME, ...)               \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                            \
  Java_com_roy_android_ripple_core_sqlite_SQLiteDatabase_##FXN_NAME   \
  (JNIEnv* env, jclass, __VA_ARGS__)

#define FXN_SQLITE_STATEMENT(RETURN_TYPE, FXN_NAME, ...)              \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                            \
  Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_##FXN_NAME  \
  (JNIEnv* env, jclass, __VA_ARGS__)

#define FXN_SQLITE_CURSOR(RETURN_TYPE, FXN_NAME, ...)                 \
  extern "C" JNIEXPORT RETURN_TYPE JNICALL                            \
  Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_##FXN_NAME     \
  (JNIEnv* env, jclass, __VA_ARGS__)

FXN_SQLITE_DATABASE(jlong, nativeOpen, jbyteArray path);
FXN_SQLITE_DATABASE(void, nativeClose, jlong handle);

FXN_SQLITE_STATEMENT(jlong, nativePrepare, jlong handle, jstring sql);
FXN_SQLITE_STATEMENT(void, nativeFinalize, jlong handle);
FXN_SQLITE_STATEMENT(void, nativeReset, jlong handle);
FXN_SQLITE_STATEMENT(jint, nativeParameterCount, jlong handle);
FXN_SQLITE_STATEMENT(void, nativeBindNull, jlong handle, jint index);
FXN_SQLITE_STATEMENT(void, nativeBindLong, jlong handle, jint index, jlong value);
FXN_SQLITE_STATEMENT(void, nativeBindDouble, jlong handle, jint index, jdouble value);
FXN_SQLITE_STATEMENT(void, nativeBindString, jlong handle, jint index, jstring value);
FXN_SQLITE_STATEMENT(void, nativeBindBlob, jlong handle, jint index, jbyteArray value);
FXN_SQLITE_STATEMENT(jboolean, nativeStep, jlong handle);

FXN_SQLITE_CURSOR(jint, nativeCount, jlong handle);
FXN_SQLITE_CURSOR(jint, nativeType, jlong handle, jint index);
FXN_SQLITE_CURSOR(jlong, nativeLong, jlong handle, jint index);
FXN_SQLITE_CURSOR(jdouble, nativeDouble, jlong handle, jint index);
FXN_SQLITE_CURSOR(jstring, nativeString, jlong handle, jint index);
FXN_SQLITE_CURSOR(jbyteArray, nativeBlob, jlong handle, jint index);
