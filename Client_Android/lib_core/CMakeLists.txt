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

# Cross-compile the runtime and all its transitive C++ dependencies for the same ABI.
set(ABSL_PROPAGATE_CXX_STD ON CACHE BOOL "" FORCE)
add_subdirectory("${absl_dir}" absl EXCLUDE_FROM_ALL)
set(protobuf_BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_PROTOC_BINARIES OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_LIBUPB OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(protobuf_INSTALL OFF CACHE BOOL "" FORCE)
set(protobuf_LOCAL_DEPENDENCIES_ONLY ON CACHE BOOL "" FORCE)
set(protobuf_WITH_ZLIB OFF CACHE BOOL "" FORCE)
add_subdirectory("${protobuf_dir}" protobuf EXCLUDE_FROM_ALL)

# Host protoc runs only at build time. Every ABI has its own generated output tree.
get_filename_component(protocol_dir "${CMAKE_CURRENT_SOURCE_DIR}/../../Protocol" ABSOLUTE)
set(generated_dir "${CMAKE_CURRENT_BINARY_DIR}/generated")
file(GLOB schemas CONFIGURE_DEPENDS "${protocol_dir}/ripple/v1/*.proto")
set(generated)
foreach(schema IN LISTS schemas)
  get_filename_component(name "${schema}" NAME_WE)
  list(APPEND generated "${generated_dir}/ripple/v1/${name}.pb.cc" "${generated_dir}/ripple/v1/${name}.pb.h")
endforeach()
add_custom_command(
  OUTPUT ${generated}
  COMMAND "${CMAKE_COMMAND}" -E make_directory "${generated_dir}"
  COMMAND "${protoc}" "--proto_path=${protocol_dir}" "--cpp_out=${generated_dir}" ${schemas}
  DEPENDS "${protoc}" ${schemas}
  VERBATIM
)

add_library(ripple SHARED
  src/main/cpp/ripple_core.cpp
  src/main/cpp/session/session_controller.cpp
  src/main/cpp/transport/probe.cpp
  src/main/cpp/transport/tls_stream.cpp
  ${generated}
)
# OpenSSL can be provisioned independently while the Protobuf runtime is being built.
add_custom_target(ripple_openssl_inputs DEPENDS
  "${ssl_dir}/include/openssl/ssl.h" "${ssl_dir}/lib/libssl.a" "${ssl_dir}/lib/libcrypto.a"
)
add_dependencies(ripple ripple_openssl_inputs)
target_include_directories(ripple PRIVATE "${generated_dir}" "${ssl_dir}/include")
target_link_libraries(ripple PRIVATE protobuf::libprotobuf "${ssl_dir}/lib/libssl.a" "${ssl_dir}/lib/libcrypto.a" dl)
set_target_properties(ripple PROPERTIES CXX_VISIBILITY_PRESET hidden VISIBILITY_INLINES_HIDDEN ON)
target_link_options(ripple PRIVATE "-Wl,--exclude-libs,ALL")
