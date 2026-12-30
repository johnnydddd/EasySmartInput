#pragma once
#include "../tsf/Engine.h"
#include <atomic>
#include <filesystem>
#include <functional>
#include <mutex>
#include <string>
#include <thread>

namespace esi::settings {

struct TierProgress {
    std::wstring state = L"not_installed"; // not_installed | downloading | verifying | installed | failed
    double progress = 0.0;
    std::wstring activeProvider = L"CPU";
    std::wstring error;
};

// 管理 Windows 本機 ONNX AI 模型（標準版 102M / 進階版 325M）的一鍵下載、
// 本機 ZIP 匯入、SHA-256 校驗、DirectML 偏好切換、移除與 GitHub Release 更新檢查。
class ModelAndUpdateManager {
    std::filesystem::path resources_;
    std::filesystem::path userDir_;
    std::mutex mutex_;
    TierProgress standard_;
    TierProgress advanced_;
    std::atomic<bool> cancelStandard_{false};
    std::atomic<bool> cancelAdvanced_{false};
    std::thread standardWorker_;
    std::thread advancedWorker_;
    std::function<void()> onChanged_;

    static std::filesystem::path modelFolder(const std::filesystem::path& userDir, bool advanced);
    static bool isInstalled(const std::filesystem::path& folder) noexcept;
    void refreshFromDiskLocked() noexcept;
    void notify() noexcept;
    bool installZipArchive(const std::filesystem::path& zipPath, bool advanced,
                           const std::wstring& expectedSha256, std::wstring& outError);

public:
    ModelAndUpdateManager(std::filesystem::path resources, std::filesystem::path userDir,
                          std::function<void()> onChanged);
    ~ModelAndUpdateManager();

    json::JsonObject statusJson();
    void syncProviderPreference(const std::wstring& provider);
    void startDownload(bool advanced);
    bool importLocalArchive(bool advanced, const std::filesystem::path& zipPath, std::wstring& outError);
    void cancelDownload(bool advanced);
    bool removeModel(bool advanced, std::wstring& outError);

    static json::JsonObject checkLatestRelease(const std::wstring& currentVersion);
};

} // namespace esi::settings
