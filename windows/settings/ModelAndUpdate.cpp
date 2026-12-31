#include "ModelAndUpdate.h"
#include <bcrypt.h>
#include <winhttp.h>
#include <algorithm>
#include <array>
#include <fstream>
#include <iomanip>
#include <sstream>
#include <vector>

namespace esi::settings {
namespace {

constexpr wchar_t kUserAgent[] = L"EasySmartInput-Windows-Settings/1.0";

struct WinHttpHandle {
    HINTERNET h = nullptr;
    ~WinHttpHandle() { if (h) WinHttpCloseHandle(h); }
};

bool fileExists(const std::filesystem::path& p) noexcept {
    std::error_code ec;
    return std::filesystem::is_regular_file(p, ec);
}

bool computeFileSha256(const std::filesystem::path& path, std::wstring& hexOut) {
    BCRYPT_ALG_HANDLE alg = nullptr;
    BCRYPT_HASH_HANDLE hash = nullptr;
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, nullptr, 0) < 0) return false;
    struct AlgGuard { BCRYPT_ALG_HANDLE h; ~AlgGuard() { if (h) BCryptCloseAlgorithmProvider(h, 0); } } ag{alg};

    DWORD objLen = 0, cbData = 0;
    if (BCryptGetProperty(alg, BCRYPT_OBJECT_LENGTH, reinterpret_cast<PUCHAR>(&objLen),
                          sizeof(objLen), &cbData, 0) < 0) return false;
    std::vector<UCHAR> hashObj(objLen);
    if (BCryptCreateHash(alg, &hash, hashObj.data(), objLen, nullptr, 0, 0) < 0) return false;
    struct HashGuard { BCRYPT_HASH_HANDLE h; ~HashGuard() { if (h) BCryptDestroyHash(h); } } hg{hash};

    std::ifstream file(path, std::ios::binary);
    if (!file) return false;
    std::array<char, 65536> buf{};
    while (file) {
        file.read(buf.data(), static_cast<std::streamsize>(buf.size()));
        const auto got = file.gcount();
        if (got > 0) {
            if (BCryptHashData(hash, reinterpret_cast<PUCHAR>(buf.data()),
                               static_cast<ULONG>(got), 0) < 0) return false;
        }
    }
    std::array<UCHAR, 32> digest{};
    if (BCryptFinishHash(hash, digest.data(), static_cast<ULONG>(digest.size()), 0) < 0) return false;
    std::wostringstream ss;
    ss << std::hex << std::setfill(L'0');
    for (UCHAR b : digest) ss << std::setw(2) << static_cast<int>(b);
    hexOut = ss.str();
    return true;
}

bool httpGetString(const std::wstring& host, const std::wstring& path, std::string& bodyOut) {
    WinHttpHandle session{WinHttpOpen(kUserAgent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                                      WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0)};
    if (!session.h) return false;
    WinHttpSetTimeouts(session.h, 8000, 10000, 10000, 15000);
    WinHttpHandle conn{WinHttpConnect(session.h, host.c_str(), INTERNET_DEFAULT_HTTPS_PORT, 0)};
    if (!conn.h) return false;
    WinHttpHandle req{WinHttpOpenRequest(conn.h, L"GET", path.c_str(), nullptr, WINHTTP_NO_REFERER,
                                         WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE)};
    if (!req.h) return false;
    const wchar_t headers[] = L"Accept: application/vnd.github+json\r\n";
    if (!WinHttpSendRequest(req.h, headers, static_cast<DWORD>(-1), WINHTTP_NO_REQUEST_DATA, 0, 0, 0) ||
        !WinHttpReceiveResponse(req.h, nullptr)) return false;

    DWORD status = 0, statusSize = sizeof(status);
    if (!WinHttpQueryHeaders(req.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                             WINHTTP_HEADER_NAME_BY_INDEX, &status, &statusSize, WINHTTP_NO_HEADER_INDEX) ||
        status < 200 || status >= 300) return false;

    bodyOut.clear();
    for (;;) {
        DWORD avail = 0;
        if (!WinHttpQueryDataAvailable(req.h, &avail)) return false;
        if (!avail) break;
        const size_t offset = bodyOut.size();
        if (offset + avail > 4 * 1024 * 1024) return false;
        bodyOut.resize(offset + avail);
        DWORD read = 0;
        if (!WinHttpReadData(req.h, bodyOut.data() + offset, avail, &read)) return false;
        bodyOut.resize(offset + read);
    }
    return true;
}

bool httpDownloadToFile(const std::wstring& fullUrl, const std::filesystem::path& dest,
                        std::atomic<bool>& cancelled,
                        const std::function<void(double)>& onProgress,
                        std::wstring& outError) {
    URL_COMPONENTSW parts{};
    parts.dwStructSize = sizeof(parts);
    wchar_t hostBuf[256]{};
    wchar_t pathBuf[2048]{};
    parts.lpszHostName = hostBuf;
    parts.dwHostNameLength = ARRAYSIZE(hostBuf);
    parts.lpszUrlPath = pathBuf;
    parts.dwUrlPathLength = ARRAYSIZE(pathBuf);
    if (!WinHttpCrackUrl(fullUrl.c_str(), 0, 0, &parts) || parts.nScheme != INTERNET_SCHEME_HTTPS) {
        outError = L"不支援的模型下載網址";
        return false;
    }
    WinHttpHandle session{WinHttpOpen(kUserAgent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                                      WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0)};
    if (!session.h) { outError = L"無法建立網路連線"; return false; }
    WinHttpSetTimeouts(session.h, 10000, 15000, 15000, 60000);
    DWORD redirectPolicy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
    WinHttpSetOption(session.h, WINHTTP_OPTION_REDIRECT_POLICY, &redirectPolicy, sizeof(redirectPolicy));
    WinHttpHandle conn{WinHttpConnect(session.h, hostBuf, parts.nPort, 0)};
    if (!conn.h) { outError = L"無法連線至下載伺服器"; return false; }
    WinHttpHandle req{WinHttpOpenRequest(conn.h, L"GET", pathBuf, nullptr, WINHTTP_NO_REFERER,
                                         WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE)};
    if (!req.h) { outError = L"無法建立下載請求"; return false; }
    if (!WinHttpSendRequest(req.h, WINHTTP_NO_ADDITIONAL_HEADERS, 0, WINHTTP_NO_REQUEST_DATA, 0, 0, 0) ||
        !WinHttpReceiveResponse(req.h, nullptr)) {
        outError = L"下載請求失敗，請檢查網路連線";
        return false;
    }
    DWORD status = 0, statusSize = sizeof(status);
    if (!WinHttpQueryHeaders(req.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                             WINHTTP_HEADER_NAME_BY_INDEX, &status, &statusSize, WINHTTP_NO_HEADER_INDEX) ||
        status < 200 || status >= 300) {
        outError = L"伺服器尚未提供此模型壓縮檔（HTTP " + std::to_wstring(status) + L"）";
        return false;
    }
    wchar_t lenBuf[64]{};
    DWORD lenBytes = sizeof(lenBuf);
    uint64_t totalBytes = 0;
    if (WinHttpQueryHeaders(req.h, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_HEADER_NAME_BY_INDEX,
                            lenBuf, &lenBytes, WINHTTP_NO_HEADER_INDEX)) {
        totalBytes = _wcstoui64(lenBuf, nullptr, 10);
    }

    std::ofstream out(dest, std::ios::binary | std::ios::trunc);
    if (!out) { outError = L"無法建立暫存下載檔案"; return false; }
    std::array<char, 65536> buf{};
    uint64_t received = 0;
    double lastReported = -1.0;
    for (;;) {
        if (cancelled.load()) {
            outError = L"已取消下載";
            return false;
        }
        DWORD avail = 0;
        if (!WinHttpQueryDataAvailable(req.h, &avail)) { outError = L"下載中斷"; return false; }
        if (!avail) break;
        const DWORD chunk = std::min<DWORD>(avail, static_cast<DWORD>(buf.size()));
        DWORD read = 0;
        if (!WinHttpReadData(req.h, buf.data(), chunk, &read)) { outError = L"讀取下載資料失敗"; return false; }
        if (read == 0) break;
        out.write(buf.data(), static_cast<std::streamsize>(read));
        received += read;
        if (totalBytes > 0) {
            const double ratio = std::clamp(static_cast<double>(received) / static_cast<double>(totalBytes), 0.0, 1.0);
            if (ratio - lastReported >= 0.02 || ratio >= 1.0) {
                lastReported = ratio;
                onProgress(ratio);
            }
        }
    }
    out.flush();
    return out.good();
}

std::vector<int> parseSemver(const std::wstring& raw) {
    std::wstring s = raw;
    if (!s.empty() && (s.front() == L'v' || s.front() == L'V')) s.erase(s.begin());
    std::vector<int> parts;
    std::wstringstream ss(s);
    std::wstring item;
    while (std::getline(ss, item, L'.')) {
        parts.push_back(_wtoi(item.c_str()));
    }
    while (parts.size() < 3) parts.push_back(0);
    return parts;
}

bool isNewerVersion(const std::wstring& candidate, const std::wstring& current) {
    const auto a = parseSemver(candidate);
    const auto b = parseSemver(current);
    for (size_t i = 0; i < 3; ++i) {
        if (a[i] != b[i]) return a[i] > b[i];
    }
    return false;
}

bool extractZipWithPowerShell(const std::filesystem::path& zip, const std::filesystem::path& staging) {
    std::wstring cmd = L"powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -Command \""
                       L"Expand-Archive -LiteralPath '" + zip.wstring() + L"' -DestinationPath '" +
                       staging.wstring() + L"' -Force\"";
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    if (!CreateProcessW(nullptr, cmd.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW,
                        nullptr, nullptr, &si, &pi)) {
        return false;
    }
    WaitForSingleObject(pi.hProcess, 300000);
    DWORD code = 1;
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return code == 0;
}

} // namespace

ModelAndUpdateManager::ModelAndUpdateManager(
    std::filesystem::path resources, std::filesystem::path userDir, std::function<void()> onChanged)
    : resources_(std::move(resources)), userDir_(std::move(userDir)), onChanged_(std::move(onChanged)) {
    std::lock_guard<std::mutex> lock(mutex_);
    refreshFromDiskLocked();
}

ModelAndUpdateManager::~ModelAndUpdateManager() {
    cancelStandard_.store(true);
    cancelAdvanced_.store(true);
    if (standardWorker_.joinable()) standardWorker_.join();
    if (advancedWorker_.joinable()) advancedWorker_.join();
}

std::filesystem::path ModelAndUpdateManager::modelFolder(const std::filesystem::path& userDir, bool advanced) {
    return userDir / L"Models" / (advanced ? L"macbert-large-onnx-v1" : L"macbert-base-tw-onnx-v1");
}

bool ModelAndUpdateManager::isInstalled(const std::filesystem::path& folder) noexcept {
    return fileExists(folder / L"model.onnx") && fileExists(folder / L"vocab.txt");
}

void ModelAndUpdateManager::refreshFromDiskLocked() noexcept {
    auto updateTier = [&](TierProgress& tp, bool advanced) {
        if (tp.state == L"downloading" || tp.state == L"verifying") return;
        const auto folder = modelFolder(userDir_, advanced);
        if (isInstalled(folder)) {
            tp.state = L"installed";
            tp.progress = 1.0;
            tp.activeProvider = fileExists(folder / L"use-directml") ? L"DirectML / 自動" : L"CPU";
            tp.error.clear();
        } else if (tp.state != L"failed") {
            tp.state = L"not_installed";
            tp.progress = 0.0;
        }
    };
    updateTier(standard_, false);
    updateTier(advanced_, true);
}

void ModelAndUpdateManager::notify() noexcept {
    if (onChanged_) {
        try { onChanged_(); } catch (...) {}
    }
}

json::JsonObject ModelAndUpdateManager::statusJson() {
    std::lock_guard<std::mutex> lock(mutex_);
    refreshFromDiskLocked();
    const bool hasRuntime = fileExists(resources_ / L"ai" / L"EasySmartInputAI.exe");
    auto encode = [](const TierProgress& tp) {
        json::JsonObject obj;
        obj.SetNamedValue(L"state", json::JsonValue::CreateStringValue(tp.state));
        obj.SetNamedValue(L"progress", json::JsonValue::CreateNumberValue(tp.progress));
        obj.SetNamedValue(L"active_provider", json::JsonValue::CreateStringValue(tp.activeProvider));
        if (!tp.error.empty()) {
            obj.SetNamedValue(L"error", json::JsonValue::CreateStringValue(tp.error));
        }
        return obj;
    };
    json::JsonObject root;
    root.SetNamedValue(L"has_runtime", json::JsonValue::CreateBooleanValue(hasRuntime));
    root.SetNamedValue(L"standard", encode(standard_));
    root.SetNamedValue(L"advanced", encode(advanced_));
    return root;
}

void ModelAndUpdateManager::syncProviderPreference(const std::wstring& provider) {
    const bool wantDml = (provider == L"auto" || provider == L"directml");
    std::error_code ec;
    for (bool adv : {false, true}) {
        const auto folder = modelFolder(userDir_, adv);
        if (!isInstalled(folder)) continue;
        const auto marker = folder / L"use-directml";
        if (wantDml) {
            std::ofstream f(marker, std::ios::binary | std::ios::trunc);
        } else {
            std::filesystem::remove(marker, ec);
        }
    }
}

bool ModelAndUpdateManager::installZipArchive(
    const std::filesystem::path& zipPath, bool advanced,
    const std::wstring& expectedSha256, std::wstring& outError) {
    if (!expectedSha256.empty()) {
        std::wstring actualSha;
        if (!computeFileSha256(zipPath, actualSha) || _wcsicmp(actualSha.c_str(), expectedSha256.c_str()) != 0) {
            outError = L"模型壓縮檔 SHA-256 校驗失敗";
            return false;
        }
    }

    const auto modelsRoot = userDir_ / L"Models";
    std::error_code ec;
    std::filesystem::create_directories(modelsRoot, ec);
    const auto staging = modelsRoot / (L".staging-" + std::to_wstring(GetTickCount64()));
    std::filesystem::create_directories(staging, ec);
    struct StagingCleanup {
        std::filesystem::path dir;
        ~StagingCleanup() { std::error_code e; std::filesystem::remove_all(dir, e); }
    } cleanup{staging};

    if (!extractZipWithPowerShell(zipPath, staging)) {
        outError = L"解壓模型壓縮檔失敗";
        return false;
    }
    if (!isInstalled(staging)) {
        outError = L"壓縮檔缺少 model.onnx 或 vocab.txt";
        return false;
    }

    // 預設啟用自動 DirectML 嘗試（推論程序失敗時自動退回 CPU）
    { std::ofstream f(staging / L"use-directml", std::ios::binary | std::ios::trunc); }

    const auto destination = modelFolder(userDir_, advanced);
    std::filesystem::remove_all(destination, ec);
    std::filesystem::rename(staging, destination, ec);
    if (ec) {
        outError = L"無法寫入模型目錄，請先關閉正在使用模型的應用程式";
        return false;
    }
    return true;
}

void ModelAndUpdateManager::startDownload(bool advanced) {
    std::thread& worker = advanced ? advancedWorker_ : standardWorker_;
    std::atomic<bool>& cancelFlag = advanced ? cancelAdvanced_ : cancelStandard_;
    if (worker.joinable()) {
        cancelFlag.store(true);
        worker.join();
    }
    cancelFlag.store(false);
    {
        std::lock_guard<std::mutex> lock(mutex_);
        TierProgress& tp = advanced ? advanced_ : standard_;
        tp.state = L"downloading";
        tp.progress = 0.0;
        tp.error.clear();
    }
    notify();

    worker = std::thread([this, advanced]() {
        std::atomic<bool>& cancelFlag = advanced ? cancelAdvanced_ : cancelStandard_;
        auto setFail = [&](const std::wstring& msg) {
            std::lock_guard<std::mutex> lock(mutex_);
            TierProgress& tp = advanced ? advanced_ : standard_;
            tp.state = cancelFlag.load() ? L"not_installed" : L"failed";
            tp.progress = 0.0;
            tp.error = cancelFlag.load() ? L"" : msg;
            notify();
        };

        std::wstring archiveUrl;
        std::wstring shaUrl;
        std::wstring expectedSha;
        if (!advanced) {
            // 標準版 102M 直接自 Hugging Face 鎖定 commit 下載自訓台灣繁中雙任務 ONNX 模型並驗證內建 SHA-256
            archiveUrl = L"https://huggingface.co/sk20220/easysmartinput-macbert-base-zh-tw/resolve/d1a8fefebe7368cec0c1c7ad38c99cf0edd5d59c/exports/EasySmartInput-MacBERT-Base-TW-ONNX-v1.zip";
            expectedSha = L"a6cdf9c04a4e909acb8558ba8d366289107def2a8b705a5e06b3f9c2bbe7255d";
        } else {
            // 進階版從 GitHub Latest Release 自動定位對應等級的 ONNX 模型資產與 .sha256
            std::string releaseJson;
            if (!httpGetString(L"api.github.com", L"/repos/johnnydddd/EasySmartInput/releases/latest", releaseJson)) {
                setFail(L"無法連線至 GitHub Releases，您也可以改用「從本機 ZIP 匯入」");
                return;
            }
            const std::wstring needle = L"MacBERT-Large-ONNX";
            try {
                const auto doc = json::JsonObject::Parse(winrt::to_hstring(releaseJson));
                for (const auto& item : doc.GetNamedArray(L"assets")) {
                    const auto asset = item.GetObject();
                    const std::wstring name(asset.GetNamedString(L"name"));
                    const std::wstring url(asset.GetNamedString(L"browser_download_url"));
                    if (name.find(needle) != std::wstring::npos) {
                        if (name.size() > 4 && name.substr(name.size() - 4) == L".zip") archiveUrl = url;
                        if (name.size() > 7 && name.substr(name.size() - 7) == L".sha256") shaUrl = url;
                    }
                }
            } catch (...) {
                setFail(L"解析 GitHub Release 資訊失敗");
                return;
            }
            if (archiveUrl.empty()) {
                setFail(L"最新 Release 尚未附上此等級的 Windows ONNX 模型，請改用本機 ZIP 匯入");
                return;
            }
        }

        const auto tempZip = userDir_ / L"Models" / (L".download-" + std::to_wstring(GetTickCount64()) + L".zip");
        std::error_code ec;
        std::filesystem::create_directories(tempZip.parent_path(), ec);
        struct ZipGuard {
            std::filesystem::path p;
            ~ZipGuard() { std::error_code e; std::filesystem::remove(p, e); }
        } zg{tempZip};

        std::wstring err;
        const bool ok = httpDownloadToFile(archiveUrl, tempZip, cancelFlag, [&](double ratio) {
            std::lock_guard<std::mutex> lock(mutex_);
            (advanced ? advanced_ : standard_).progress = ratio;
            notify();
        }, err);
        if (!ok) {
            setFail(err);
            return;
        }

        {
            std::lock_guard<std::mutex> lock(mutex_);
            TierProgress& tp = advanced ? advanced_ : standard_;
            tp.state = L"verifying";
            tp.progress = 1.0;
        }
        notify();

        if (expectedSha.empty() && !shaUrl.empty()) {
            const auto shaTemp = tempZip.wstring() + L".sha256";
            std::wstring ignored;
            if (httpDownloadToFile(shaUrl, shaTemp, cancelFlag, [](double) {}, ignored)) {
                std::ifstream sf(shaTemp);
                std::string token;
                if (sf >> token && token.size() == 64) {
                    expectedSha = std::wstring(winrt::to_hstring(token));
                }
            }
            std::filesystem::remove(shaTemp, ec);
        }

        if (!installZipArchive(tempZip, advanced, expectedSha, err)) {
            setFail(err);
            return;
        }

        {
            std::lock_guard<std::mutex> lock(mutex_);
            TierProgress& tp = advanced ? advanced_ : standard_;
            tp.state = L"installed";
            tp.progress = 1.0;
            tp.error.clear();
            refreshFromDiskLocked();
        }
        notify();
    });
}

bool ModelAndUpdateManager::importLocalArchive(
    bool advanced, const std::filesystem::path& zipPath, std::wstring& outError) {
    const bool ok = installZipArchive(zipPath, advanced, L"", outError);
    if (ok) {
        std::lock_guard<std::mutex> lock(mutex_);
        refreshFromDiskLocked();
        notify();
    }
    return ok;
}

void ModelAndUpdateManager::cancelDownload(bool advanced) {
    (advanced ? cancelAdvanced_ : cancelStandard_).store(true);
}

bool ModelAndUpdateManager::removeModel(bool advanced, std::wstring& outError) {
    const auto folder = modelFolder(userDir_, advanced);
    std::error_code ec;
    std::filesystem::remove_all(folder, ec);
    if (ec) {
        outError = L"無法移除模型檔案，請稍後再試";
        return false;
    }
    {
        std::lock_guard<std::mutex> lock(mutex_);
        TierProgress& tp = advanced ? advanced_ : standard_;
        tp.state = L"not_installed";
        tp.progress = 0.0;
        tp.error.clear();
    }
    notify();
    return true;
}

json::JsonObject ModelAndUpdateManager::checkLatestRelease(const std::wstring& currentVersion) {
    json::JsonObject out;
    std::string body;
    if (!httpGetString(L"api.github.com", L"/repos/johnnydddd/EasySmartInput/releases/latest", body)) {
        out.SetNamedValue(L"status", json::JsonValue::CreateStringValue(L"error"));
        out.SetNamedValue(L"message", json::JsonValue::CreateStringValue(L"無法連線至 GitHub，請稍後再試。"));
        return out;
    }
    try {
        const auto doc = json::JsonObject::Parse(winrt::to_hstring(body));
        const std::wstring tag(doc.GetNamedString(L"tag_name"));
        std::wstring latest = (!tag.empty() && (tag.front() == L'v' || tag.front() == L'V')) ? tag.substr(1) : tag;
        std::wstring url(doc.GetNamedString(L"html_url"));
        if (doc.HasKey(L"assets")) {
            for (const auto& item : doc.GetNamedArray(L"assets")) {
                const auto asset = item.GetObject();
                const std::wstring name(asset.GetNamedString(L"name"));
                if (name.find(L"windows-x64") != std::wstring::npos &&
                    name.size() > 4 && name.substr(name.size() - 4) == L".msi") {
                    url = std::wstring(asset.GetNamedString(L"browser_download_url"));
                    break;
                }
            }
        }
        if (isNewerVersion(latest, currentVersion)) {
            out.SetNamedValue(L"status", json::JsonValue::CreateStringValue(L"available"));
            out.SetNamedValue(L"latest_version", json::JsonValue::CreateStringValue(latest));
            out.SetNamedValue(L"release_url", json::JsonValue::CreateStringValue(url));
            out.SetNamedValue(L"message", json::JsonValue::CreateStringValue(L"有新版本 v" + latest + L" 可供下載。"));
        } else {
            out.SetNamedValue(L"status", json::JsonValue::CreateStringValue(L"up_to_date"));
            out.SetNamedValue(L"message", json::JsonValue::CreateStringValue(L"目前已是最新版本 v" + currentVersion + L"。"));
        }
    } catch (...) {
        out.SetNamedValue(L"status", json::JsonValue::CreateStringValue(L"error"));
        out.SetNamedValue(L"message", json::JsonValue::CreateStringValue(L"無法解析版本更新資料。"));
    }
    return out;
}

} // namespace esi::settings
