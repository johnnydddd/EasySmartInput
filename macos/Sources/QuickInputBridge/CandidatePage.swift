import Foundation

public struct CandidatePage {
    public let indices: Range<Int>
    public let pageIndex: Int
    public let pageCount: Int
    public let previousIndex: Int?
    public let nextIndex: Int?
    public init(count: Int, selectedIndex: Int?, pageSize: Int) {
        let count = max(0, count), size = max(1, pageSize)
        pageCount = count == 0 ? 0 : (count + size - 1) / size
        let selected = min(max(0, selectedIndex ?? 0), max(0, count - 1))
        pageIndex = selected / size
        let start = pageIndex * size
        indices = start..<min(start + size, count)
        previousIndex = pageIndex > 0 ? start - size : nil
        nextIndex = start + size < count ? start + size : nil
    }
}
