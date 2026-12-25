cmake_minimum_required(VERSION 3.24)
project(FerroUI_Gaming_Dx12Host LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(FERROUI_XBOX_GDKX "Build for Xbox Series X|S GDKX (d3d12_x.h + PresentX)" OFF)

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

if(WIN32)
    if(FERROUI_XBOX_GDKX)
        target_compile_definitions(FerroUI.Gaming.Dx12Host PRIVATE FERROUI_XBOX_GDKX=1 PROGPU_XBOX_GDKX=1)
        target_link_libraries(FerroUI.Gaming.Dx12Host PRIVATE d3d12_xs xgameplatform xgameruntime gameinput)
    else()
        target_link_libraries(FerroUI.Gaming.Dx12Host PRIVATE d3d12 dxgi dxguid)
    endif()
endif()
