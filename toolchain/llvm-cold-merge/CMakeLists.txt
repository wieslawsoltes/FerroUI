cmake_minimum_required(VERSION 3.20)
project(FerroUIColdMerge LANGUAGES CXX)

set(LLVM_SOURCE_DIR "" CACHE PATH "Matching LLVM source directory")
set(LLVM_GENERATED_DIR "" CACHE PATH "Build directory containing LLVM's generated headers")
set(RUST_LLVM_LIBRARY "" CACHE FILEPATH "Bundled libLLVM of the rustc that will load the pass")
set(NEXTFM_SOURCE_DIR "" CACHE PATH "Patched LLVM Next Function Merging checkout for the optional experiment")

if(NOT EXISTS "${LLVM_SOURCE_DIR}/include/llvm/Plugins/PassPlugin.h" OR
   NOT EXISTS "${LLVM_GENERATED_DIR}/include/llvm/CodeGen/GenVT.inc" OR
   NOT EXISTS "${RUST_LLVM_LIBRARY}")
    message(FATAL_ERROR "Supply the matching LLVM sources, generated headers and rustc library. See README.md.")
endif()

function(add_ferroui_llvm_plugin target)
    add_library(${target} MODULE ${ARGN})
    target_compile_features(${target} PRIVATE cxx_std_17)
    target_compile_definitions(${target} PRIVATE NDEBUG)
    target_compile_options(${target} PRIVATE -fno-rtti -fno-exceptions)
    target_include_directories(${target} PRIVATE "${LLVM_SOURCE_DIR}/include" "${LLVM_GENERATED_DIR}/include")
    target_link_libraries(${target} PRIVATE "${RUST_LLVM_LIBRARY}")
    target_link_options(${target} PRIVATE -Wl,--no-undefined)
endfunction()

add_ferroui_llvm_plugin(FerroUIColdMerge cold_merge.cpp)
add_ferroui_llvm_plugin(FerroUIProfileSize profile_size.cpp)

if(NEXTFM_SOURCE_DIR)
    set(nextfm_ipo "${NEXTFM_SOURCE_DIR}/lib/Transforms/IPO")
    add_ferroui_llvm_plugin(FerroUIF3M experiments/nextfm_driver.cpp
        "${nextfm_ipo}/ExtractGV2.cpp"
        "${nextfm_ipo}/FunctionMerging.cpp"
        "${nextfm_ipo}/FunctionMergingUtils.cpp"
        "${nextfm_ipo}/FunctionSizeEstimation.cpp"
        "${nextfm_ipo}/LegacySequenceAligner.cpp"
        "${nextfm_ipo}/SALSSACodeGen.cpp"
        "${nextfm_ipo}/MSA/BlockAlignment.cpp"
        "${nextfm_ipo}/MSA/HyFMMultipleSequenceAligner.cpp"
        "${nextfm_ipo}/MSA/MultipleSequenceAligner.cpp"
        "${nextfm_ipo}/MSA/NeedlemanWunschMultipleSequenceAligner.cpp")
    target_compile_features(FerroUIF3M PRIVATE cxx_std_20)
    target_compile_definitions(FerroUIF3M PRIVATE LLVM_NEXT_FM_STANDALONE)
    target_include_directories(FerroUIF3M PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}" "${NEXTFM_SOURCE_DIR}/include")
endif()
