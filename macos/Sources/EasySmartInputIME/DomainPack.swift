import Foundation

struct DomainPack: Decodable, Identifiable {
    let id: Int
    let name: String
    let examples: String
    let count: Int

    static func load(from resources: URL?) -> [DomainPack] {
        guard let url = resources?.appendingPathComponent("dictionaries/domains.json"),
              let data = try? Data(contentsOf: url),
              let packs = try? JSONDecoder().decode([DomainPack].self, from: data),
              packs.allSatisfy({ (0..<64).contains($0.id) && $0.count > 0 }),
              Set(packs.map(\.id)).count == packs.count else { return [] }
        return packs
    }
}
