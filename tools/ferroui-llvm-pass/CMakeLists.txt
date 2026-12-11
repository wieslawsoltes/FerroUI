cmake_minimum_required(VERSION 3.20)
project(ferroui-llvm-pass LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(LLVM REQUIRED CONFIG)
message(STATUS "Found LLVM ${LLVM_PACKAGE_VERSION} (${LLVM_CMAKE_DIR})")

include_directories(SYSTEM ${LLVM_INCLUDE_DIRS})
separate_arguments(LLVM_DEFINITIONS_LIST NATIVE_COMMAND ${LLVM_DEFINITIONS})
add_definitions(${LLVM_DEFINITIONS_LIST})

add_library(ferroui_size_pass MODULE FerroUISizePass.cpp)

if(NOT LLVM_ENABLE_RTTI)
  target_compile_options(ferroui_size_pass PRIVATE -fno-rtti)
endif()
if(NOT LLVM_ENABLE_EH)
  target_compile_options(ferroui_size_pass PRIVATE -fno-exceptions)
endif()

if(APPLE)
  target_link_options(ferroui_size_pass PRIVATE -undefined dynamic_lookup)
  set_target_properties(ferroui_size_pass PROPERTIES SUFFIX ".dylib")
endif()
