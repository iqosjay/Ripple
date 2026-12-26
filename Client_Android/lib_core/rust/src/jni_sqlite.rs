//! SQLiteDatabase, SQLiteStatement and SQLiteCursor share the Java connection's owner thread.
use crate::{guard, next_handle};
use jni::{
    objects::{JByteArray, JClass, JString, JThrowable, JValue},
    sys::{jboolean, jbyteArray, jdouble, jint, jlong, jstring},
    JNIEnv,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{c_char, c_int, c_void, CStr},
    ptr, slice,
};

const OK: i32 = 0;
const TOO_BIG: i32 = 18;
const MISUSE: i32 = 21;
const ROW: i32 = 100;
const DONE: i32 = 101;
const NULL: i32 = 5;
const OPEN_READWRITE: i32 = 0x0000_0002;
const OPEN_CREATE: i32 = 0x0000_0004;
const OPEN_FULLMUTEX: i32 = 0x0001_0000;
const OPEN_NOFOLLOW: i32 = 0x0100_0000;
const DEFENSIVE: i32 = 1010;
const TRUSTED_SCHEMA: i32 = 1017;
// SQLITE_TRANSIENT is the pointer-sized sentinel -1. SQLite copies the buffer before returning.
const TRANSIENT: *const c_void = usize::MAX as *const c_void;

type Db = *mut c_void;
type Stmt = *mut c_void;
type SqlResult<T> = Result<T, i32>;

extern "C" {
    fn sqlite3_open_v2(path: *const c_char, db: *mut Db, flags: c_int, vfs: *const c_char)
        -> c_int;
    fn sqlite3_busy_timeout(db: Db, ms: c_int) -> c_int;
    fn sqlite3_db_config(db: Db, op: c_int, ...) -> c_int;
    fn sqlite3_errcode(db: Db) -> c_int;
    fn sqlite3_close(db: Db) -> c_int;
    fn sqlite3_close_v2(db: Db) -> c_int;
    fn sqlite3_prepare16_v2(
        db: Db,
        sql: *const c_void,
        bytes: c_int,
        stmt: *mut Stmt,
        tail: *mut *const c_void,
    ) -> c_int;
    fn sqlite3_finalize(stmt: Stmt) -> c_int;
    fn sqlite3_reset(stmt: Stmt) -> c_int;
    fn sqlite3_clear_bindings(stmt: Stmt) -> c_int;
    fn sqlite3_bind_parameter_count(stmt: Stmt) -> c_int;
    fn sqlite3_bind_null(stmt: Stmt, index: c_int) -> c_int;
    fn sqlite3_bind_int64(stmt: Stmt, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_double(stmt: Stmt, index: c_int, value: f64) -> c_int;
    fn sqlite3_bind_text16(
        stmt: Stmt,
        index: c_int,
        data: *const c_void,
        bytes: c_int,
        destructor: *const c_void,
    ) -> c_int;
    fn sqlite3_bind_blob(
        stmt: Stmt,
        index: c_int,
        data: *const c_void,
        bytes: c_int,
        destructor: *const c_void,
    ) -> c_int;
    fn sqlite3_bind_zeroblob(stmt: Stmt, index: c_int, bytes: c_int) -> c_int;
    fn sqlite3_step(stmt: Stmt) -> c_int;
    fn sqlite3_column_count(stmt: Stmt) -> c_int;
    fn sqlite3_data_count(stmt: Stmt) -> c_int;
    fn sqlite3_column_type(stmt: Stmt, index: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: Stmt, index: c_int) -> i64;
    fn sqlite3_column_double(stmt: Stmt, index: c_int) -> f64;
    fn sqlite3_column_text16(stmt: Stmt, index: c_int) -> *const u16;
    fn sqlite3_column_bytes16(stmt: Stmt, index: c_int) -> c_int;
    fn sqlite3_column_blob(stmt: Stmt, index: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: Stmt, index: c_int) -> c_int;
}

struct Database(Db);

impl Drop for Database {
    fn drop(&mut self) {
        // Thread exit can leave statements alive. SQLite then defers release until finalization.
        unsafe { sqlite3_close_v2(self.0) };
    }
}

struct Statement {
    raw: Stmt,
    db: Db,
}

impl Drop for Statement {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.raw) };
    }
}

impl Statement {
    fn check(&self, code: i32) -> SqlResult<()> {
        if code == OK {
            Ok(())
        } else {
            Err(unsafe { sqlite3_errcode(self.db) })
        }
    }

    fn reset(&self) -> SqlResult<()> {
        // reset returns the previous step error, already reported to the caller.
        unsafe { sqlite3_reset(self.raw) };
        self.check(unsafe { sqlite3_clear_bindings(self.raw) })
    }

    fn bind_text(&self, index: i32, value: &[u16]) -> SqlResult<()> {
        let bytes = utf16_size(value)?;
        self.check(unsafe {
            sqlite3_bind_text16(self.raw, index, value.as_ptr().cast(), bytes, TRANSIENT)
        })
    }

    fn bind_blob(&self, index: i32, value: &[u8]) -> SqlResult<()> {
        if value.is_empty() {
            return self.check(unsafe { sqlite3_bind_zeroblob(self.raw, index, 0) });
        }
        let bytes = i32::try_from(value.len()).map_err(|_| TOO_BIG)?;
        self.check(unsafe {
            sqlite3_bind_blob(self.raw, index, value.as_ptr().cast(), bytes, TRANSIENT)
        })
    }

    fn step(&self) -> SqlResult<bool> {
        match unsafe { sqlite3_step(self.raw) } {
            ROW => Ok(true),
            DONE => Ok(false),
            _ => Err(unsafe { sqlite3_errcode(self.db) }),
        }
    }
}

// The Java API is thread-confined. A stale, cross-thread or wrong-kind handle can never be a pointer.
#[derive(Default)]
struct Store {
    databases: HashMap<i64, Database>,
    statements: HashMap<i64, Statement>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

impl Store {
    fn open(&mut self, filename: &[u8]) -> SqlResult<i64> {
        let path = CStr::from_bytes_with_nul(filename).map_err(|_| MISUSE)?;
        let flags = OPEN_CREATE | OPEN_READWRITE | OPEN_FULLMUTEX | OPEN_NOFOLLOW;
        let mut db = Database(ptr::null_mut());
        unsafe {
            let code = sqlite3_open_v2(path.as_ptr(), &mut db.0, flags, ptr::null());
            if db.0.is_null() {
                return Err(MISUSE);
            }
            if code != OK {
                return Err(sqlite3_errcode(db.0));
            }
            sqlite3_busy_timeout(db.0, 5000);
            sqlite3_db_config(db.0, DEFENSIVE, 1, ptr::null_mut::<c_int>());
            sqlite3_db_config(db.0, TRUSTED_SCHEMA, 0, ptr::null_mut::<c_int>());
        }
        let handle = next_handle();
        self.databases.insert(handle, db);
        Ok(handle)
    }

    fn close(&mut self, handle: i64) -> SqlResult<()> {
        if handle == 0 {
            return Ok(());
        }
        let db = self.databases.get_mut(&handle).ok_or(MISUSE)?;
        // Unlike close_v2, close refuses to invalidate live statements. Keep the handle on failure.
        if unsafe { sqlite3_close(db.0) } != OK {
            return Err(unsafe { sqlite3_errcode(db.0) });
        }
        db.0 = ptr::null_mut();
        self.databases.remove(&handle);
        Ok(())
    }

    fn prepare(&mut self, handle: i64, sql: &[u16]) -> SqlResult<i64> {
        let db = self.databases.get(&handle).ok_or(MISUSE)?.0;
        let bytes = utf16_size(sql)?;
        let mut raw = ptr::null_mut();
        let code = unsafe {
            sqlite3_prepare16_v2(db, sql.as_ptr().cast(), bytes, &mut raw, ptr::null_mut())
        };
        if code != OK || raw.is_null() {
            return Err(unsafe { sqlite3_errcode(db) });
        }
        let handle = next_handle();
        self.statements.insert(handle, Statement { raw, db });
        Ok(handle)
    }

    fn statement(&self, handle: i64) -> SqlResult<&Statement> {
        self.statements.get(&handle).ok_or(MISUSE)
    }

    fn column(&self, handle: i64, index: i32) -> SqlResult<Stmt> {
        let stmt = self.statement(handle)?.raw;
        if (0..unsafe { sqlite3_data_count(stmt) }).contains(&index) {
            Ok(stmt)
        } else {
            Err(MISUSE)
        }
    }
}

fn utf16_size(text: &[u16]) -> SqlResult<i32> {
    i32::try_from(std::mem::size_of_val(text)).map_err(|_| TOO_BIG)
}

// JNI's modified UTF-8 helpers cannot preserve every Java UTF-16 code unit.
fn utf16(env: &JNIEnv, text: JString) -> SqlResult<Vec<u16>> {
    if text.is_null() {
        return Err(MISUSE);
    }
    let raw = env.get_raw();
    let jni = unsafe { &**raw };
    let text = text.into_raw();
    let length = unsafe { jni.GetStringLength.ok_or(MISUSE)?(raw, text) };
    if !(0..=i32::MAX / 2).contains(&length) {
        return Err(TOO_BIG);
    }
    let mut units = vec![0; length as usize];
    if length > 0 {
        unsafe { jni.GetStringRegion.ok_or(MISUSE)?(raw, text, 0, length, units.as_mut_ptr()) };
        if env.exception_check().unwrap_or(true) {
            return Err(MISUSE);
        }
    }
    Ok(units)
}

fn invoke<T: Default>(
    mut env: JNIEnv,
    action: impl FnOnce(&JNIEnv, &mut Store) -> SqlResult<T>,
) -> T {
    let result = guard(Err(MISUSE), || {
        STORE.with(|store| {
            let mut store = store.try_borrow_mut().map_err(|_| MISUSE)?;
            action(&env, &mut store)
        })
    });
    result.unwrap_or_else(|code| {
        // Never overwrite a pending JVM exception or expose SQL, filenames or private data.
        if !env.exception_check().unwrap_or(true) {
            if let Ok(error) = env.new_object(
                "com/roy/android/ripple/core/sqlite/SQLiteException",
                "(I)V",
                &[JValue::Int(code & 0xff)],
            ) {
                let _ = env.throw(JThrowable::from(error));
            }
        }
        T::default()
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteDatabase_nativeOpen"]
pub extern "system" fn open(env: JNIEnv, _: JClass, path: JByteArray) -> jlong {
    invoke(env, |env, store| {
        store.open(&env.convert_byte_array(path).map_err(|_| MISUSE)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteDatabase_nativeClose"]
pub extern "system" fn close(env: JNIEnv, _: JClass, handle: jlong) {
    invoke(env, |_, store| store.close(handle))
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativePrepare"]
pub extern "system" fn prepare(env: JNIEnv, _: JClass, handle: jlong, sql: JString) -> jlong {
    invoke(env, |env, store| store.prepare(handle, &utf16(env, sql)?))
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeFinalize"]
pub extern "system" fn finalize(env: JNIEnv, _: JClass, handle: jlong) {
    invoke(env, |_, store| {
        store.statements.remove(&handle);
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeReset"]
pub extern "system" fn reset(env: JNIEnv, _: JClass, handle: jlong) {
    invoke(env, |_, store| store.statement(handle)?.reset())
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeParameterCount"]
pub extern "system" fn parameter_count(env: JNIEnv, _: JClass, handle: jlong) -> jint {
    invoke(env, |_, store| {
        Ok(unsafe { sqlite3_bind_parameter_count(store.statement(handle)?.raw) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeBindNull"]
pub extern "system" fn bind_null(env: JNIEnv, _: JClass, handle: jlong, index: jint) {
    invoke(env, |_, store| {
        let stmt = store.statement(handle)?;
        stmt.check(unsafe { sqlite3_bind_null(stmt.raw, index) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeBindLong"]
pub extern "system" fn bind_long(env: JNIEnv, _: JClass, handle: jlong, index: jint, value: jlong) {
    invoke(env, |_, store| {
        let stmt = store.statement(handle)?;
        stmt.check(unsafe { sqlite3_bind_int64(stmt.raw, index, value) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeBindDouble"]
pub extern "system" fn bind_double(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
    value: jdouble,
) {
    invoke(env, |_, store| {
        let stmt = store.statement(handle)?;
        stmt.check(unsafe { sqlite3_bind_double(stmt.raw, index, value) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeBindString"]
pub extern "system" fn bind_string(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
    value: JString,
) {
    invoke(env, |env, store| {
        store
            .statement(handle)?
            .bind_text(index, &utf16(env, value)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeBindBlob"]
pub extern "system" fn bind_blob(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
    value: JByteArray,
) {
    invoke(env, |env, store| {
        let data = env.convert_byte_array(value).map_err(|_| MISUSE)?;
        store.statement(handle)?.bind_blob(index, &data)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteStatement_nativeStep"]
pub extern "system" fn step(env: JNIEnv, _: JClass, handle: jlong) -> jboolean {
    invoke(env, |_, store| Ok(store.statement(handle)?.step()?.into()))
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeCount"]
pub extern "system" fn count(env: JNIEnv, _: JClass, handle: jlong) -> jint {
    invoke(env, |_, store| {
        Ok(unsafe { sqlite3_column_count(store.statement(handle)?.raw) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeType"]
pub extern "system" fn column_type(env: JNIEnv, _: JClass, handle: jlong, index: jint) -> jint {
    invoke(env, |_, store| {
        Ok(unsafe { sqlite3_column_type(store.column(handle, index)?, index) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeLong"]
pub extern "system" fn column_long(env: JNIEnv, _: JClass, handle: jlong, index: jint) -> jlong {
    invoke(env, |_, store| {
        Ok(unsafe { sqlite3_column_int64(store.column(handle, index)?, index) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeDouble"]
pub extern "system" fn column_double(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
) -> jdouble {
    invoke(env, |_, store| {
        Ok(unsafe { sqlite3_column_double(store.column(handle, index)?, index) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeString"]
pub extern "system" fn column_string(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
) -> jstring {
    invoke(env, |env, store| {
        let stmt = store.column(handle, index)?;
        let text = unsafe { sqlite3_column_text16(stmt, index) };
        if text.is_null() {
            return Ok(ptr::null_mut());
        }
        // Copy before any conversion, reset or step can invalidate SQLite's buffer.
        let length = unsafe { sqlite3_column_bytes16(stmt, index) } / 2;
        let raw = env.get_raw();
        Ok(unsafe { (**raw).NewString.ok_or(MISUSE)?(raw, text, length) })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_sqlite_SQLiteCursor_nativeBlob"]
pub extern "system" fn column_blob(
    env: JNIEnv,
    _: JClass,
    handle: jlong,
    index: jint,
) -> jbyteArray {
    invoke(env, |env, store| {
        let stmt = store.column(handle, index)?;
        if unsafe { sqlite3_column_type(stmt, index) } == NULL {
            return Ok(ptr::null_mut());
        }
        let bytes = unsafe { sqlite3_column_blob(stmt, index) };
        let length = unsafe { sqlite3_column_bytes(stmt, index) };
        let data = if bytes.is_null() || length <= 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(bytes, length as usize) }
        };
        Ok(env
            .byte_array_from_slice(data)
            .map_err(|_| MISUSE)?
            .into_raw())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(store: &mut Store, db: i64, sql: &str) -> i64 {
        store
            .prepare(db, &sql.encode_utf16().collect::<Vec<_>>())
            .unwrap()
    }

    #[test]
    fn busy_close_preserves_statement_and_stale_handles_are_rejected() {
        let mut store = Store::default();
        let db = store.open(b":memory:\0").unwrap();
        let handle = prepare(&mut store, db, "SELECT ?");
        assert!(store.statement(db).is_err());
        assert_eq!(store.close(handle), Err(MISUSE));
        assert_eq!(store.close(db), Err(5)); // SQLITE_BUSY
        assert_eq!(store.column(handle, 0), Err(MISUSE));
        let stmt = store.statement(handle).unwrap();
        assert_eq!(stmt.bind_blob(2, &[]), Err(25)); // SQLITE_RANGE
        assert!(stmt.step().unwrap());
        assert!(store.column(handle, 0).is_ok());
        assert_eq!(store.column(handle, 1), Err(MISUSE));
        store.statements.remove(&handle);
        assert!(store.statement(handle).is_err());
        store.close(db).unwrap();
        assert_eq!(store.close(db), Err(MISUSE));
    }

    #[test]
    fn text_and_blob_bindings_preserve_lengths_empty_values_and_nulls() {
        let mut store = Store::default();
        let db = store.open(b":memory:\0").unwrap();
        let handle = prepare(&mut store, db, "SELECT ?, ?, ?, ?, ?");
        let stmt = store.statement(handle).unwrap();
        let text: Vec<_> = "涟\0音🌊".encode_utf16().collect();
        stmt.bind_text(1, &text).unwrap();
        stmt.bind_text(2, &[]).unwrap();
        stmt.bind_blob(3, &[0, 0xff, 0x80]).unwrap();
        stmt.bind_blob(4, &[]).unwrap();
        assert!(stmt.step().unwrap());
        unsafe {
            let units = sqlite3_column_text16(stmt.raw, 0);
            assert!(!units.is_null());
            assert_eq!(
                sqlite3_column_bytes16(stmt.raw, 0),
                utf16_size(&text).unwrap()
            );
            assert_eq!(slice::from_raw_parts(units, text.len()), text);
            assert_eq!(sqlite3_column_type(stmt.raw, 1), 3); // SQLITE_TEXT
            assert_eq!(sqlite3_column_bytes16(stmt.raw, 1), 0);
            let bytes = sqlite3_column_blob(stmt.raw, 2);
            assert!(!bytes.is_null());
            assert_eq!(sqlite3_column_bytes(stmt.raw, 2), 3);
            assert_eq!(slice::from_raw_parts(bytes, 3), &[0, 0xff, 0x80]);
            assert_eq!(sqlite3_column_type(stmt.raw, 3), 4); // SQLITE_BLOB
            assert_eq!(sqlite3_column_bytes(stmt.raw, 3), 0);
            assert_eq!(sqlite3_column_type(stmt.raw, 4), NULL);
        }
        assert!(!stmt.step().unwrap());
        stmt.reset().unwrap();
        assert!(stmt.step().unwrap());
        for index in 0..5 {
            assert_eq!(unsafe { sqlite3_column_type(stmt.raw, index) }, NULL);
        }
    }
}
