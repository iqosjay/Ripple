cmake_minimum_required(VERSION 3.22.1)

# protoc derives both the output path and the descriptor identity from the import path.
# Relocate only C++ includes so reflection still sees the canonical ripple/v1/*.proto names.
if(NOT IS_ABSOLUTE "${staging_dir}" OR NOT IS_ABSOLUTE "${pb_dir}" OR NOT pb_names)
  message(FATAL_ERROR "Expected absolute staging_dir and pb_dir paths and a list of schema names.")
endif()

# Parallel ABI builds must not rewrite the shared source files at the same time.
file(LOCK "${CMAKE_CURRENT_LIST_DIR}/../build/protobuf/publish.lock" GUARD PROCESS TIMEOUT 60)
file(MAKE_DIRECTORY "${pb_dir}")
foreach(name IN LISTS pb_names)
  foreach(extension IN ITEMS cc h)
    set(filename "${name}.pb.${extension}")
    set(staged "${staging_dir}/ripple/v1/${filename}")
    set(output "${pb_dir}/${filename}")
    file(READ "${staged}" content)
    string(REPLACE "#include \"ripple/v1/" "#include \"pb/" content "${content}")
    # CONFIGURE supplies the final LF and preserves timestamps of unchanged files.
    string(REGEX REPLACE "\n$" "" content "${content}")
    file(CONFIGURE OUTPUT "${output}" CONTENT "@content@" @ONLY NEWLINE_STYLE LF)
    file(REMOVE "${staged}")
  endforeach()
endforeach()
