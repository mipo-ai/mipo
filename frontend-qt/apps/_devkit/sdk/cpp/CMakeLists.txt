cmake_minimum_required(VERSION 3.24)
project(MipoSdkCpp VERSION 2.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Network)

add_library(mipo-sdk-cpp STATIC
    mipo_sdk_client.h
    mipo_sdk_client.cpp
)
target_include_directories(mipo-sdk-cpp PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(mipo-sdk-cpp PUBLIC Qt6::Core Qt6::Network)
