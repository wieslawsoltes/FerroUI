cmake_minimum_required(VERSION 3.24)
project(ferroui_godot LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(ferroui_godot SHARED
    src/ferroui_overlay_node.hpp
    src/ferroui_godot_extension.cpp
)

target_include_directories(ferroui_godot PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../src/FerroUI.CApi/include"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../bindings/cpp"
)
