cmake_minimum_required(VERSION 3.22.1)
project(ripple_core LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)

if(NOT RIPPLE_NATIVE_DEPS OR NOT IS_ABSOLUTE "${RIPPLE_NATIVE_DEPS}")
  message(FATAL_ERROR "Set RIPPLE_NATIVE_DEPS or rippleNativeDeps to an absolute path. See lib_core/README.md.")
endif()

set(cpp_dir "${CMAKE_CURRENT_SOURCE_DIR}/src/main/cpp")

option(RIPPLE_TEST_SQLITE_JNI "Build the SQLite bridge for JVM tests" OFF)
if(ANDROID OR RIPPLE_TEST_SQLITE_JNI)
  set(sqlite_dir "${RIPPLE_NATIVE_DEPS}/sqlite-amalgamation-3550000")
  if(NOT EXISTS "${sqlite_dir}/sqlite3.c" OR NOT EXISTS "${sqlite_dir}/sqlite3.h")
    message(FATAL_ERROR "Missing SQLite 3.55.0 amalgamation. See lib_core/README.md.")
  endif()
  add_library(ripple_sqlite STATIC "${sqlite_dir}/sqlite3.c")
  target_include_directories(ripple_sqlite PUBLIC "${sqlite_dir}")
  target_compile_definitions(ripple_sqlite PRIVATE SQLITE_OMIT_LOAD_EXTENSION SQLITE_SECURE_DELETE SQLITE_TEMP_STORE=3 SQLITE_DQS=0)
  set_target_properties(ripple_sqlite PROPERTIES C_VISIBILITY_PRESET hidden)
endif()

if(NOT ANDROID)
  if(RIPPLE_TEST_SQLITE_JNI)
    find_package(JNI REQUIRED)
    add_library(ripple_sqlite_jni SHARED src/main/cpp/jni_sqlite.cpp)
    target_include_directories(ripple_sqlite_jni PRIVATE ${JNI_INCLUDE_DIRS})
    target_link_libraries(ripple_sqlite_jni PRIVATE ripple_sqlite)
  endif()

  enable_testing()
  # Only the path may enter the CMake cache. The test reads the fixture at runtime.
  set(RIPPLE_TEST_DEBUG_PASSWORD_FILE "" CACHE FILEPATH "Private input file for the optional host password test")
  if(RIPPLE_TEST_DEBUG_PASSWORD_FILE)
    find_package(OpenSSL 3 REQUIRED COMPONENTS Crypto)
    add_executable(ripple_debug_password_test src/test/cpp/debug_password_test.cpp src/main/cpp/debug_password.cpp)
    target_include_directories(ripple_debug_password_test PRIVATE "${cpp_dir}")
    target_link_libraries(ripple_debug_password_test PRIVATE OpenSSL::Crypto)
    add_test(NAME ripple_debug_password COMMAND ripple_debug_password_test "${RIPPLE_TEST_DEBUG_PASSWORD_FILE}")
  endif()
  return()
endif()

# Compile Rust for the same ABI, API and NDK as the enclosing JNI target.
find_program(cargo NAMES cargo HINTS "$ENV{CARGO_HOME}/bin" "$ENV{USERPROFILE}/.cargo/bin" "$ENV{HOME}/.cargo/bin" NO_CMAKE_FIND_ROOT_PATH REQUIRED)
set(ssl_dir "${RIPPLE_NATIVE_DEPS}/openssl-3.5.10/${ANDROID_ABI}")
set(protoc "${RIPPLE_NATIVE_DEPS}/bin/protoc")
if(CMAKE_HOST_WIN32)
  string(APPEND protoc ".exe")
endif()
foreach(input IN ITEMS "${protoc}" "${ssl_dir}/include/openssl/crypto.h" "${ssl_dir}/lib/libcrypto.a")
  if(NOT EXISTS "${input}")
    message(FATAL_ERROR "Missing native dependency: ${input}. See lib_core/README.md.")
  endif()
endforeach()

set(triple_armeabi-v7a armv7-linux-androideabi)
set(triple_arm64-v8a aarch64-linux-android)
set(triple_x86 i686-linux-android)
set(triple_x86_64 x86_64-linux-android)
set(triple "${triple_${ANDROID_ABI}}")
if(NOT triple)
  message(FATAL_ERROR "Unsupported Android ABI: ${ANDROID_ABI}")
endif()
set(profile debug)
set(profile_args)
if(NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
  set(profile release)
  list(APPEND profile_args --release)
endif()
get_filename_component(workspace "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
set(adapter "${CMAKE_CURRENT_SOURCE_DIR}/rust")
set(cargo_dir "${CMAKE_CURRENT_SOURCE_DIR}/build/rust")
set(archive "${cargo_dir}/${triple}/${profile}/libripple_android.a")
file(GLOB_RECURSE rust_inputs CONFIGURE_DEPENDS
  "${workspace}/Protocol/ripple/v1/*.proto"
  "${workspace}/Protocol/rust/src/*.rs"
  "${workspace}/Client_Core/src/*.rs"
  "${adapter}/src/*.rs"
)
add_custom_command(
  OUTPUT "${archive}"
  COMMAND "${CMAKE_COMMAND}" -E env
    "ANDROID_NDK_HOME=${CMAKE_ANDROID_NDK}" "PROTOC=${protoc}" "CARGO_TARGET_DIR=${cargo_dir}"
    "${cargo}" ndk -t "${ANDROID_ABI}" -P "${CMAKE_SYSTEM_VERSION}" build --locked -p ripple-android ${profile_args}
  WORKING_DIRECTORY "${adapter}"
  DEPENDS ${rust_inputs} "${protoc}" "${workspace}/Cargo.toml" "${workspace}/Cargo.lock"
    "${workspace}/Protocol/rust/Cargo.toml" "${workspace}/Protocol/rust/build.rs"
    "${workspace}/Client_Core/Cargo.toml" "${adapter}/Cargo.toml"
  VERBATIM
)
add_custom_target(ripple_rust DEPENDS "${archive}")
add_library(ripple SHARED
  src/main/cpp/debug_password.cpp
  src/main/cpp/jni_ripple_client.cpp
  src/main/cpp/jni_ripple_core.cpp
  src/main/cpp/jni_session_controller.cpp
  src/main/cpp/jni_sqlite.cpp
)
add_dependencies(ripple ripple_rust)
target_include_directories(ripple PRIVATE "${cpp_dir}" "${ssl_dir}/include")
target_link_libraries(ripple PRIVATE ripple_sqlite "${archive}" "${ssl_dir}/lib/libcrypto.a" android log dl m)
set_target_properties(ripple PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
target_link_options(ripple PRIVATE "-Wl,--exclude-libs,ALL")
