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

set(ssl_dir "${RIPPLE_NATIVE_DEPS}/openssl-3.5.10/${ANDROID_ABI}")
set(absl_dir "${RIPPLE_NATIVE_DEPS}/abseil-cpp-20250814.1")
set(protobuf_dir "${RIPPLE_NATIVE_DEPS}/protobuf-37.1")
set(protoc "${RIPPLE_NATIVE_DEPS}/bin/protoc")
if(CMAKE_HOST_WIN32)
  string(APPEND protoc ".exe")
endif()
foreach(input IN ITEMS "${absl_dir}/CMakeLists.txt" "${protobuf_dir}/third_party/utf8_range/CMakeLists.txt" "${protoc}")
  if(NOT EXISTS "${input}")
    message(FATAL_ERROR "Missing native dependency: ${input}. See lib_core/README.md.")
  endif()
endforeach()

# Use the same runtime sources for the host codec test and each Android ABI.
set(ABSL_PROPAGATE_CXX_STD ON CACHE BOOL "" FORCE)
add_subdirectory("${absl_dir}" absl EXCLUDE_FROM_ALL)
if(MSVC)
  # Match the dynamic C runtime used by the host executable and Abseil.
  set(protobuf_MSVC_STATIC_RUNTIME OFF CACHE BOOL "" FORCE)
endif()
set(protobuf_BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_PROTOC_BINARIES OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_LIBUPB OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(protobuf_INSTALL OFF CACHE BOOL "" FORCE)
set(protobuf_LOCAL_DEPENDENCIES_ONLY ON CACHE BOOL "" FORCE)
set(protobuf_WITH_ZLIB OFF CACHE BOOL "" FORCE)
add_subdirectory("${protobuf_dir}" protobuf EXCLUDE_FROM_ALL)

# All variants use the same C++ sources. Keep protoc's intermediate files separate.
get_filename_component(protocol_dir "${CMAKE_CURRENT_SOURCE_DIR}/../../Protocol" ABSOLUTE)
set(cpp_dir "${CMAKE_CURRENT_SOURCE_DIR}/src/main/cpp")
set(pb_dir "${cpp_dir}/pb")
if(ANDROID)
  set(staging_dir "${CMAKE_CURRENT_SOURCE_DIR}/build/protobuf/${CMAKE_BUILD_TYPE}/${ANDROID_ABI}")
else()
  set(staging_dir "${CMAKE_CURRENT_BINARY_DIR}/protobuf-staging")
endif()
set(collect_pb "${CMAKE_CURRENT_SOURCE_DIR}/cmake/collect_pb.cmake")
file(GLOB schemas CONFIGURE_DEPENDS "${protocol_dir}/ripple/v1/*.proto")
set(pb_files)
set(pb_names)
foreach(schema IN LISTS schemas)
  get_filename_component(name "${schema}" NAME_WLE)
  list(APPEND pb_names "${name}")
  list(APPEND pb_files "${pb_dir}/${name}.pb.cc" "${pb_dir}/${name}.pb.h")
endforeach()
add_custom_command(
  OUTPUT ${pb_files}
  COMMAND "${CMAKE_COMMAND}" -E make_directory "${staging_dir}"
  COMMAND "${protoc}" "--proto_path=${protocol_dir}" "--cpp_out=${staging_dir}" ${schemas}
  COMMAND "${CMAKE_COMMAND}" "-Dstaging_dir=${staging_dir}" "-Dpb_dir=${pb_dir}" "-Dpb_names=${pb_names}" -P "${collect_pb}"
  DEPENDS "${protoc}" "${collect_pb}" ${schemas}
  VERBATIM
)
source_group("pb" FILES ${pb_files})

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
    add_library(ripple_sqlite_jni SHARED src/main/cpp/sqlite/jni_sqlite.cpp)
    target_include_directories(ripple_sqlite_jni PRIVATE ${JNI_INCLUDE_DIRS})
    target_link_libraries(ripple_sqlite_jni PRIVATE ripple_sqlite)
  endif()

  # Exercise the production framing code without a JVM, network connection or device.
  enable_testing()
  add_executable(ripple_codec_test
    src/test/cpp/codec_test.cpp
    src/main/cpp/transport/codec.cpp
    src/main/cpp/session/chat_sync.cpp
    src/main/cpp/session/group_rpc.cpp
    src/main/cpp/session/login_identity.cpp
    src/main/cpp/session/message_text.cpp
    ${pb_files}
  )
  target_include_directories(ripple_codec_test PRIVATE "${cpp_dir}")
  target_link_libraries(ripple_codec_test PRIVATE protobuf::libprotobuf utf8_validity)
  if(MSVC)
    target_compile_options(ripple_codec_test PRIVATE /utf-8 /bigobj)
  endif()
  add_test(NAME ripple_codec COMMAND ripple_codec_test)

  add_executable(ripple_message_text_test src/test/cpp/message_text_test.cpp src/main/cpp/session/message_text.cpp)
  target_include_directories(ripple_message_text_test PRIVATE "${cpp_dir}")
  target_link_libraries(ripple_message_text_test PRIVATE utf8_validity)
  add_test(NAME ripple_message_text COMMAND ripple_message_text_test)

  add_executable(ripple_login_identity_test src/test/cpp/login_identity_test.cpp src/main/cpp/session/login_identity.cpp)
  target_include_directories(ripple_login_identity_test PRIVATE "${cpp_dir}")
  add_test(NAME ripple_login_identity COMMAND ripple_login_identity_test)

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

add_library(ripple SHARED
  src/main/cpp/debug_password.cpp
  src/main/cpp/jni_ripple_core.cpp
  src/main/cpp/session/chat_sync.cpp
  src/main/cpp/session/ripple_client.cpp
  src/main/cpp/session/group_rpc.cpp
  src/main/cpp/session/direct_rpc.cpp
  src/main/cpp/session/jni_ripple_client.cpp
  src/main/cpp/session/jni_session_controller.cpp
  src/main/cpp/session/login_identity.cpp
  src/main/cpp/session/media_transfer.cpp
  src/main/cpp/session/message_text.cpp
  src/main/cpp/session/session_controller.cpp
  src/main/cpp/sqlite/jni_sqlite.cpp
  src/main/cpp/transport/channel.cpp
  src/main/cpp/transport/codec.cpp
  src/main/cpp/transport/connection.cpp
  src/main/cpp/transport/event_looper.cpp
  src/main/cpp/transport/probe.cpp
  src/main/cpp/transport/rpc_session.cpp
  ${pb_files}
)
# OpenSSL can be provisioned independently while the Protobuf runtime is being built.
add_custom_target(ripple_openssl_inputs DEPENDS
  "${ssl_dir}/include/openssl/ssl.h" "${ssl_dir}/lib/libssl.a" "${ssl_dir}/lib/libcrypto.a"
)
add_dependencies(ripple ripple_openssl_inputs)
target_include_directories(ripple PRIVATE "${cpp_dir}" "${ssl_dir}/include")
target_link_libraries(ripple PRIVATE ripple_sqlite protobuf::libprotobuf "${ssl_dir}/lib/libssl.a" "${ssl_dir}/lib/libcrypto.a" dl)
set_target_properties(ripple PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
target_link_options(ripple PRIVATE "-Wl,--exclude-libs,ALL")
