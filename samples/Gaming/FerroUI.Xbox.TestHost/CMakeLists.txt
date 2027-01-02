cmake_minimum_required(VERSION 3.24)
project(FerroUI_Xbox_TestHost LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(FERROUI_XBOX_GDKX "Target Xbox Series X|S GDKX (d3d12_x + PresentX)" OFF)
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

add_executable(FerroUI.Xbox.TestHost
    src/main.cpp
)

target_include_directories(FerroUI.Xbox.TestHost PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../src/FerroUI.CApi/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../bindings/cpp"
)

target_link_libraries(FerroUI.Xbox.TestHost PRIVATE "${FERROUI_CAPI_LIBRARY}")

if(NOT WIN32)
    get_filename_component(FERROUI_CAPI_RPATH "${FERROUI_CAPI_LIBRARY}" DIRECTORY)
    set_target_properties(FerroUI.Xbox.TestHost PROPERTIES BUILD_RPATH "${FERROUI_CAPI_RPATH}")
endif()

if(FERROUI_XBOX_GDKX)
    target_compile_definitions(FerroUI.Xbox.TestHost PRIVATE FERROUI_XBOX_GDKX=1)
endif()
