cmake_minimum_required(VERSION 3.22)
project(EasySmartInput LANGUAGES CXX RC)
if(NOT MSVC)
  message(FATAL_ERROR "Use the Visual Studio MSVC toolchain")
endif()
option(ESI_TSF_ONLY "僅建置 Thin TSF DLL（供 32 位元 x86 宿主使用）" OFF)
if(NOT ESI_TSF_ONLY AND NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
  message(FATAL_ERROR "Full Windows build requires x64; pass -DESI_TSF_ONLY=ON for x86 Thin TSF DLL")
endif()

set(CMAKE_CXX_STANDARD 17)
add_compile_options(
  $<$<COMPILE_LANGUAGE:CXX>:/W4>
  $<$<COMPILE_LANGUAGE:CXX>:/utf-8>
  $<$<COMPILE_LANGUAGE:CXX>:/EHsc>)
add_compile_definitions(UNICODE _UNICODE NOMINMAX WIN32_LEAN_AND_MEAN)

# Thin TSF Client DLL（支援 x64 與 x86 雙架構）：
# 不靜態連結大型 Rust 引擎，統一透過 Named Pipe 連線 EasySmartInputHost.exe，
# 並嵌入品牌多解析度 Logo 與工作列中／英語言列圖示（Tip.rc）。
add_library(EasySmartInput SHARED
  tsf/InputScopeGuids.cpp
  tsf/Server.cpp
  tsf/Profile.cpp
  tsf/DisplayAttribute.cpp
  tsf/LangBar.cpp
  tsf/HostClient.cpp
  tsf/LocalAI.cpp
  tsf/TextService.cpp
  ui/FluentTheme.cpp
  ui/CandidateWindow.cpp
  ui/SnippetWindow.cpp
  ui/AIHintWindow.cpp
  ui/ModeToastWindow.cpp
  resources/Tip.rc
  tsf/Service.def)
target_link_libraries(EasySmartInput PRIVATE
  windowsapp ole32 oleaut32 uuid user32 gdi32 advapi32 kernel32 shell32 d2d1 dwrite dwmapi)
# 靜態連結 CRT（/MT），避免注入 LINE 等自帶舊版 vcruntime140／msvcp140 DLL 或缺少 x86 Redist 的宿主程序時載入失敗
set_property(TARGET EasySmartInput PROPERTY MSVC_RUNTIME_LIBRARY "MultiThreaded")

if(ESI_TSF_ONLY)
  return()
endif()

set(engine "${CMAKE_CURRENT_SOURCE_DIR}/../target/x86_64-pc-windows-msvc/release/easysmartinput_ffi.lib")

add_executable(ServiceSmoke tsf/InputScopeGuids.cpp tests/ServiceSmoke.cpp)
target_link_libraries(ServiceSmoke PRIVATE windowsapp ole32 oleaut32 uuid user32 advapi32 shell32)

set(webview2 "${CMAKE_CURRENT_SOURCE_DIR}/../target/windows-webview2/sdk/build/native")
add_executable(EasySmartInputSettings WIN32
  settings/Main.cpp
  settings/ModelAndUpdate.cpp
  tsf/Profile.cpp
  resources/App.rc)
target_include_directories(EasySmartInputSettings PRIVATE "${webview2}/include")
target_link_libraries(EasySmartInputSettings PRIVATE "${engine}"
  "${webview2}/x64/WebView2Loader.dll.lib"
  windowsapp ole32 oleaut32 uuid user32 gdi32 comdlg32 dwmapi winhttp version
  ws2_32 userenv bcrypt ntdll advapi32 kernel32 shell32 synchronization)

add_library(InstallerActions SHARED installer/Actions.cpp)
set_property(TARGET InstallerActions PROPERTY MSVC_RUNTIME_LIBRARY "MultiThreaded")
target_link_libraries(InstallerActions PRIVATE msi ole32 uuid advapi32)

set(ort "${CMAKE_CURRENT_SOURCE_DIR}/../target/windows-ai/ort")
add_executable(EasySmartInputAI ai/Worker.cpp)
target_include_directories(EasySmartInputAI PRIVATE "${ort}/build/native/include")
target_link_libraries(EasySmartInputAI PRIVATE "${ort}/runtimes/win-x64/native/onnxruntime.lib" windowsapp)
