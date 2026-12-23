import Foundation

public struct AppReleaseVersion: Codable, Comparable, Equatable, Sendable {
    public let version: String
    public let build: Int

    public init(version: String, build: Int) throws {
        let parts = version.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3, parts.allSatisfy({ part in
            !part.isEmpty && part.allSatisfy { $0.isASCII && $0.isNumber }
                && Int(part) != nil && (part == "0" || part.first != "0")
        }), build > 0 else { throw EasySmartInputError.engine("版本格式無效") }
        self.version = version
        self.build = build
    }

    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        try self.init(version: values.decode(String.self, forKey: .version),
                      build: values.decode(Int.self, forKey: .build))
    }

    private enum CodingKeys: String, CodingKey { case version, build }

    public static func < (lhs: Self, rhs: Self) -> Bool {
        let left = lhs.version.split(separator: ".").compactMap { Int($0) }
        let right = rhs.version.split(separator: ".").compactMap { Int($0) }
        if left != right { return left.lexicographicallyPrecedes(right) }
        return lhs.build < rhs.build
    }
}

public struct AvailableAppUpdate: Equatable, Sendable {
    public let release: AppReleaseVersion
    public let downloadURL: URL
    public let releaseURL: URL
    public let sha256: String
    public let size: Int
}

public enum AppUpdateResult: Equatable, Sendable {
    case upToDate
    case pendingRelease(AppReleaseVersion)
    case available(AvailableAppUpdate)
}

public struct GitHubUpdateService: Sendable {
    public static let versionURL = URL(string: "https://raw.githubusercontent.com/johnnydddd/EasySmartInput/master/version.json")!
    public static let repositoryURL = URL(string: "https://github.com/johnnydddd/EasySmartInput")!
    private static let api = URL(string: "https://api.github.com/repos/johnnydddd/EasySmartInput/releases/tags")!
    private let session: URLSession

    public init(session: URLSession = .shared) { self.session = session }

    private struct Release: Decodable {
        let tag: String
        let draft: Bool
        let prerelease: Bool
        let assets: [Asset]
        private enum CodingKeys: String, CodingKey {
            case tag = "tag_name", draft, prerelease, assets
        }
    }

    private struct Asset: Decodable {
        let name: String
        let browserDownloadURL: URL
        let size: Int
        let digest: String?
        private enum CodingKeys: String, CodingKey {
            case name, browserDownloadURL = "browser_download_url", size, digest
        }
    }

    private func fetch(_ url: URL) async throws -> (Data, Int) {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        request.setValue("EasySmartInput-Updater", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, data.count <= 2 * 1024 * 1024 else {
            throw EasySmartInputError.engine("更新伺服器回應無效")
        }
        return (data, http.statusCode)
    }

    public func check(current: AppReleaseVersion) async throws -> AppUpdateResult {
        let (data, status) = try await fetch(Self.versionURL)
        guard status == 200 else { throw EasySmartInputError.engine("無法取得最新版本 (HTTP \(status))") }
        let latest = try JSONDecoder().decode(AppReleaseVersion.self, from: data)
        guard latest > current else { return .upToDate }
        let tag = "v" + latest.version
        let (releaseData, releaseStatus) = try await fetch(Self.api.appendingPathComponent(tag))
        if releaseStatus == 404 { return .pendingRelease(latest) }
        guard releaseStatus == 200 else { throw EasySmartInputError.engine("無法取得發行資訊 (HTTP \(releaseStatus))") }
        return try Self.validateRelease(releaseData, version: latest)
    }

    public static func validateRelease(_ data: Data, version: AppReleaseVersion) throws -> AppUpdateResult {
        let release = try JSONDecoder().decode(Release.self, from: data)
        let tag = "v" + version.version
        guard release.tag == tag, !release.draft, !release.prerelease else { return .pendingRelease(version) }
        let name = "EasySmartInput-\(version.version)-arm64-dev.dmg"
        let releaseURL = repositoryURL.appendingPathComponent("releases/tag/\(tag)")
        let downloadURL = repositoryURL.appendingPathComponent("releases/download/\(tag)/\(name)")
        guard let asset = release.assets.first(where: { $0.name == name }),
              asset.browserDownloadURL == downloadURL, (1...200 * 1024 * 1024).contains(asset.size),
              let digest = asset.digest, digest.hasPrefix("sha256:") else { return .pendingRelease(version) }
        let hash = String(digest.dropFirst(7)).lowercased()
        guard hash.count == 64, hash.allSatisfy({ "0123456789abcdef".contains($0) }) else {
            throw EasySmartInputError.engine("更新檔缺少有效 SHA-256")
        }
        return .available(AvailableAppUpdate(release: version, downloadURL: downloadURL,
                                             releaseURL: releaseURL, sha256: hash, size: asset.size))
    }

}
