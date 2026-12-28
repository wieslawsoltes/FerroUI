cmake_minimum_required(VERSION 3.24)
project(FerroUI_Xbox_TestHost LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(FERROUI_XBOX_GDKX "Target Xbox Series X|S GDKX (d3d12_x + PresentX)" OFF)

add_executable(FerroUI.Xbox.TestHost
    src/main.cpp
)

target_include_directories(FerroUI.Xbox.TestHost PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../src/FerroUI.CApi/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../bindings/cpp"
)

if(FERROUI_XBOX_GDKX)
    target_compile_definitions(FerroUI.Xbox.TestHost PRIVATE FERROUI_XBOX_GDKX=1)
endif()
