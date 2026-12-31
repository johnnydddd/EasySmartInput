#pragma once
#include <windows.h>
#include <cstdarg>
#include <cstdio>
#include <cwchar>
#include <string>

namespace esi::diag {

// 診斷記錄檔：%LOCALAPPDATA%\EasySmartInput\debug.log（UTF-8，每行一筆，超過 4 MB 即停止寫入）。
// 僅供排查「Edge／檔案總管／LINE 輸入卡頓」問題使用，每筆皆含時間、程序、執行緒。
inline const std::wstring& logPath() {
    static const std::wstring path = [] {
        wchar_t base[MAX_PATH]{};
        const DWORD len = GetEnvironmentVariableW(L"LOCALAPPDATA", base, ARRAYSIZE(base));
        if (!len || len >= ARRAYSIZE(base)) return std::wstring{};
        std::wstring dir = std::wstring(base) + L"\\EasySmartInput";
        CreateDirectoryW(dir.c_str(), nullptr);
        return dir + L"\\debug.log";
    }();
    return path;
}

inline const wchar_t* processName() {
    static const std::wstring name = [] {
        wchar_t path[MAX_PATH]{};
        const DWORD len = GetModuleFileNameW(nullptr, path, ARRAYSIZE(path));
        std::wstring full(path, len);
        const auto slash = full.find_last_of(L"\\/");
        return slash == std::wstring::npos ? full : full.substr(slash + 1);
    }();
    return name.c_str();
}

inline void log(const wchar_t* format, ...) noexcept {
    try {
        const auto& path = logPath();
        if (path.empty()) return;
        wchar_t body[768];
        va_list args;
        va_start(args, format);
        _vsnwprintf_s(body, _TRUNCATE, format, args);
        va_end(args);

        SYSTEMTIME t{};
        GetLocalTime(&t);
        wchar_t line[1024];
        const int n = _snwprintf_s(line, _TRUNCATE, L"%02d:%02d:%02d.%03d [%s pid=%lu tid=%lu] %s\r\n",
            t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, processName(),
            GetCurrentProcessId(), GetCurrentThreadId(), body);
        if (n <= 0) return;
        char utf8[3072];
        const int bytes = WideCharToMultiByte(CP_UTF8, 0, line, n, utf8, sizeof(utf8), nullptr, nullptr);
        if (bytes <= 0) return;
        HANDLE file = CreateFileW(path.c_str(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                  nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (file == INVALID_HANDLE_VALUE) return;
        LARGE_INTEGER size{};
        if (GetFileSizeEx(file, &size) && size.QuadPart < 4 * 1024 * 1024) {
            DWORD written = 0;
            WriteFile(file, utf8, static_cast<DWORD>(bytes), &written, nullptr);
        }
        CloseHandle(file);
    } catch (...) {}
}

// 以高精度計時器量測區段耗時（毫秒，含小數）。
class Stopwatch {
    LARGE_INTEGER start_{};

public:
    Stopwatch() noexcept { QueryPerformanceCounter(&start_); }
    double ms() const noexcept {
        LARGE_INTEGER now{}, freq{};
        QueryPerformanceCounter(&now);
        QueryPerformanceFrequency(&freq);
        return static_cast<double>(now.QuadPart - start_.QuadPart) * 1000.0 / static_cast<double>(freq.QuadPart);
    }
};

// 離開函式時自動記錄按鍵回呼的結果與總耗時。
struct KeyTrace {
    const wchar_t* name;
    WPARAM vk;
    const BOOL* eaten;
    Stopwatch watch;
    ~KeyTrace() {
        log(L"%s vk=0x%02X eaten=%d total=%.2fms", name, static_cast<unsigned>(vk),
            eaten ? static_cast<int>(*eaten) : -1, watch.ms());
    }
};

} // namespace esi::diag
