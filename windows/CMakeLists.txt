cmake_minimum_required(VERSION 3.22)
project(EasySmartInput LANGUAGES CXX)
if(NOT MSVC OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
  message(FATAL_ERROR "Use the x64 Visual Studio toolchain")
endif()
set(CMAKE_CXX_STANDARD 17)
add_compile_options(/W4 /utf-8 /EHsc)
add_compile_definitions(UNICODE _UNICODE NOMINMAX WIN32_LEAN_AND_MEAN)
set(engine "${CMAKE_CURRENT_SOURCE_DIR}/../target/x86_64-pc-windows-msvc/release/easysmartinput_ffi.lib")
add_library(EasySmartInput SHARED tsf/InputScopeGuids.cpp tsf/Server.cpp tsf/Profile.cpp tsf/LocalAI.cpp tsf/TextService.cpp ui/CandidateWindow.cpp tsf/Service.def)
target_link_libraries(EasySmartInput PRIVATE "${engine}" windowsapp ole32 oleaut32 uuid user32 gdi32
  ws2_32 userenv bcrypt ntdll advapi32 kernel32 shell32 synchronization)
add_executable(ServiceSmoke tsf/InputScopeGuids.cpp tests/ServiceSmoke.cpp)
target_link_libraries(ServiceSmoke PRIVATE windowsapp ole32 oleaut32 uuid)

add_executable(EasySmartInputSettings WIN32 settings/Main.cpp tsf/Profile.cpp)
target_link_libraries(EasySmartInputSettings PRIVATE "${engine}"
  windowsapp ole32 oleaut32 uuid user32 gdi32 comctl32 comdlg32
  ws2_32 userenv bcrypt ntdll advapi32 kernel32 shell32 synchronization)

add_library(InstallerActions SHARED installer/Actions.cpp)
set_property(TARGET InstallerActions PROPERTY MSVC_RUNTIME_LIBRARY "MultiThreaded")
target_link_libraries(InstallerActions PRIVATE msi ole32 uuid)

set(ort "${CMAKE_CURRENT_SOURCE_DIR}/../target/windows-ai/ort")
add_executable(EasySmartInputAI ai/Worker.cpp)
target_include_directories(EasySmartInputAI PRIVATE "${ort}/build/native/include")
target_link_libraries(EasySmartInputAI PRIVATE "${ort}/runtimes/win-x64/native/onnxruntime.lib" windowsapp)
