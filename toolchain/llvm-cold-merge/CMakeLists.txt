cmake_minimum_required(VERSION 3.20)
project(FerroUIColdMerge LANGUAGES CXX)

set(LLVM_SOURCE_DIR "" CACHE PATH "Matching LLVM source directory")
set(LLVM_GENERATED_DIR "" CACHE PATH "Build directory containing LLVM's generated headers")
set(RUST_LLVM_LIBRARY "" CACHE FILEPATH "Bundled libLLVM of the rustc that will load the pass")

if(NOT EXISTS "${LLVM_SOURCE_DIR}/include/llvm/Plugins/PassPlugin.h" OR
   NOT EXISTS "${LLVM_GENERATED_DIR}/include/llvm/CodeGen/GenVT.inc" OR
   NOT EXISTS "${RUST_LLVM_LIBRARY}")
    message(FATAL_ERROR "Supply the matching LLVM sources, generated headers and rustc library. See README.md.")
endif()

add_library(FerroUIColdMerge MODULE cold_merge.cpp)
target_compile_features(FerroUIColdMerge PRIVATE cxx_std_17)
target_compile_definitions(FerroUIColdMerge PRIVATE NDEBUG)
target_compile_options(FerroUIColdMerge PRIVATE -fno-rtti -fno-exceptions)
target_include_directories(FerroUIColdMerge PRIVATE "${LLVM_SOURCE_DIR}/include" "${LLVM_GENERATED_DIR}/include")
target_link_libraries(FerroUIColdMerge PRIVATE "${RUST_LLVM_LIBRARY}")
target_link_options(FerroUIColdMerge PRIVATE -Wl,--no-undefined)
