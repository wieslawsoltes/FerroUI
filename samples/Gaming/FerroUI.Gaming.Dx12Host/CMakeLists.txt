cmake_minimum_required(VERSION 3.24)
project(FerroUI_Gaming_Dx12Host LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(FERROUI_XBOX_GDKX "Build for Xbox Series X|S GDKX (d3d12_x.h + PresentX)" OFF)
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

add_executable(FerroUI.Gaming.Dx12Host
    src/main.cpp
    src/dx12_hud_overlay.hpp
)

target_include_directories(FerroUI.Gaming.Dx12Host PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../src/FerroUI.CApi/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../bindings/cpp"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../third_party/ProGPU/src/ProGPU.Native/include"
)

target_link_libraries(FerroUI.Gaming.Dx12Host PRIVATE "${FERROUI_CAPI_LIBRARY}")

if(NOT WIN32)
    get_filename_component(FERROUI_CAPI_RPATH "${FERROUI_CAPI_LIBRARY}" DIRECTORY)
    set_target_properties(FerroUI.Gaming.Dx12Host PROPERTIES BUILD_RPATH "${FERROUI_CAPI_RPATH}")
endif()

if(WIN32)
    if(FERROUI_XBOX_GDKX)
        target_compile_definitions(FerroUI.Gaming.Dx12Host PRIVATE FERROUI_XBOX_GDKX=1 PROGPU_XBOX_GDKX=1)
        target_link_libraries(FerroUI.Gaming.Dx12Host PRIVATE d3d12_xs xgameplatform xgameruntime gameinput)
    else()
        target_link_libraries(FerroUI.Gaming.Dx12Host PRIVATE d3d12 dxgi dxguid)
    endif()
endif()
