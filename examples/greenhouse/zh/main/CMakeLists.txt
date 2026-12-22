cmake_minimum_required(VERSION 3.16)
project(greenhouse CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(MSVC)
  add_compile_options(/utf-8)
endif()

find_package(Threads REQUIRED)
add_executable(greenhouse
  src/main.cpp
  src/common/logger.cpp
  src/common/config.cpp
  src/control/climate.cpp
  src/control/controller.cpp
  src/photo/leaf.cpp
  src/relay/relay.cpp)
target_include_directories(greenhouse PRIVATE include src)
target_link_libraries(greenhouse PRIVATE Threads::Threads)
