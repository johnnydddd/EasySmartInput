#pragma once

#include "HostClient.h"
#include "Profile.h"
#include <functional>
#include <optional>

namespace esi {
class LocalAI {
    HWND timer_ = nullptr;
    WNDPROC original_ = nullptr;
    HANDLE process_ = nullptr;
    HANDLE input_ = nullptr;
    HANDLE output_ = nullptr;
    std::string bytes_;
    ULONGLONG due_ = 0, deadline_ = 0, lastUse_ = 0, retry_ = 0;
    bool ready_ = false, pending_ = false, waiting_ = false, current_ = false;
    unsigned phase_ = 0;
    std::wstring tier_ = L"standard";
    std::wstring provider_ = L"auto";
    std::wstring scheduledText_;
    std::wstring evaluatedText_;

    static LRESULT CALLBACK procedure(HWND, UINT, WPARAM, LPARAM) noexcept;
    void poll();
    bool launch();
    void stop() noexcept;
public:
    // Callbacks execute on the TSF thread; request and delivery must revalidate
    // the selection with a TSF edit cookie before accessing the input engine.
    std::function<std::optional<json::JsonObject>(unsigned)> request;
    std::function<void(const json::JsonObject&)> deliver;
    ~LocalAI() { close(); }
    void configure(const std::wstring& tier, const std::wstring& provider) noexcept;
    void schedule(const std::wstring& composedText) noexcept;
    void cancel() noexcept;
    void close() noexcept;
};
}
