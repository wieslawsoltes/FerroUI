cmake_minimum_required(VERSION 3.24)
project(ferroui_godot LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(FERROUI_CAPI_LIB_DIR "" CACHE PATH "Directory containing libferroui_capi / ferroui_capi.dll.lib")

find_library(FERROUI_CAPI_LIBRARY
    NAMES ferroui_capi.dll ferroui_capi
    HINTS
        "${FERROUI_CAPI_LIB_DIR}"
        "${CMAKE_CURRENT_SOURCE_DIR}/../../../target/release"
        "${CMAKE_CURRENT_SOURCE_DIR}/../../../target/debug"
)
if(NOT FERROUI_CAPI_LIBRARY)
    message(FATAL_ERROR
        "Could not locate ferroui_capi library. Build it first with:\n"
        "  cargo build --release -p ferroui-capi --features engine-host\n"
        "or pass -DFERROUI_CAPI_LIB_DIR=<dir>.")
endif()

add_library(ferroui_godot SHARED
    src/ferroui_overlay_node.hpp
    src/ferroui_godot_extension.cpp
)

target_include_directories(ferroui_godot PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../src/FerroUI.CApi/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../bindings/cpp"
)

target_link_libraries(ferroui_godot PRIVATE "${FERROUI_CAPI_LIBRARY}")

if(NOT WIN32)
    get_filename_component(FERROUI_CAPI_RPATH "${FERROUI_CAPI_LIBRARY}" DIRECTORY)
    set_target_properties(ferroui_godot PROPERTIES BUILD_RPATH "${FERROUI_CAPI_RPATH}")
endif()
