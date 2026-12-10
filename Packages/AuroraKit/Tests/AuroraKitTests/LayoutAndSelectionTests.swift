import Foundation
import XCTest
@testable import AuroraKit

final class TreemapLayoutTests: XCTestCase {
    func testAreasAreProportionalAndInsideBounds() {
        let rect = CGRect(x: 0, y: 0, width: 600, height: 400)
        let values: [Double] = [6, 6, 4, 3, 2, 2, 1, 0]
        let rects = TreemapLayout.layout(values: values, in: rect)
        XCTAssertEqual(rects.count, values.count)
        let total = values.reduce(0, +)
        for (v, r) in zip(values, rects) where v > 0 {
            let expected = Double(rect.width * rect.height) * v / total
            XCTAssertEqual(Double(r.width * r.height), expected, accuracy: 0.5)
            XCTAssertTrue(rect.insetBy(dx: -0.01, dy: -0.01).contains(r))
        }
        XCTAssertEqual(rects.last, .zero)
        // No overlaps.
        for i in rects.indices { for j in rects.indices where i < j {
            let inter = rects[i].intersection(rects[j])
            XCTAssertTrue(inter.isNull || inter.width * inter.height < 0.01)
        } }
    }

    func testDegenerateInputs() {
        XCTAssertEqual(TreemapLayout.layout(values: [], in: CGRect(x: 0, y: 0, width: 10, height: 10)), [])
        XCTAssertEqual(TreemapLayout.layout(values: [1], in: .zero), [.zero])
        let one = TreemapLayout.layout(values: [5], in: CGRect(x: 10, y: 10, width: 100, height: 50))
        XCTAssertEqual(one[0], CGRect(x: 10, y: 10, width: 100, height: 50))
    }
}

final class DuplicateSelectionTests: XCTestCase {
    func file(_ p: String, eligible: Bool = true, risk: Risk = .yellow) -> DuplicateFile {
        DuplicateFile(path: p, logicalBytes: 10, allocatedBytes: 4096, modifiedSecs: 0,
                      identity: FileIdentity(device: 1, inode: UInt64(p.hashValue & 0xffff), isDir: false, modifiedNs: 0, length: 10),
                      risk: risk, trashEligible: eligible, notes: [])
    }

    func testCannotSelectEveryCopy() {
        let g = DuplicateGroup(contentHash: "h", logicalBytes: 10, files: [file("/a"), file("/b"), file("/c")], keepIndex: 0, keepReason: "", reclaimableBytes: 8192)
        var s = DuplicateSelection(groups: [g])
        XCTAssertTrue(s.selected.isEmpty, "nothing is selected automatically")
        XCTAssertTrue(s.toggle(g.files[1], in: g))
        XCTAssertTrue(s.toggle(g.files[2], in: g))
        XCTAssertFalse(s.toggle(g.files[0], in: g), "last copy must stay")
        XCTAssertEqual(s.selected, ["/b", "/c"])
        XCTAssertEqual(s.selectedBytes, 8192)
        XCTAssertTrue(s.requests().allSatisfy { $0.userConfirmed && $0.category == .duplicate })
    }

    func testIneligibleAndRemoval() {
        let g = DuplicateGroup(contentHash: "h", logicalBytes: 10, files: [file("/a"), file("/b", eligible: false), file("/c")], keepIndex: 2, keepReason: "", reclaimableBytes: 0)
        var s = DuplicateSelection(groups: [g])
        XCTAssertFalse(s.toggle(g.files[1], in: g))
        s.selectAllButRecommended(in: g)
        XCTAssertEqual(s.selected, ["/a"])
        s.removeFiles(["/a"])
        XCTAssertEqual(s.groups.first?.files.count, 2)
        XCTAssertEqual(s.groups.first?.files[Int(s.groups.first!.keepIndex)].path, "/c")
        s.removeFiles(["/b"])
        XCTAssertTrue(s.groups.isEmpty, "a group with one file left is no longer a duplicate group")
    }
}
