import Foundation
import XCTest
@testable import AuroraKit

/// End-to-end tests through the real Rust engine, against synthetic files in
/// a temporary directory. Never touches real user data.
final class EngineIntegrationTests: XCTestCase {
    var sandbox: URL!
    var home: URL!
    var engine: AuroraEngine!

    override func setUpWithError() throws {
        sandbox = FileManager.default.temporaryDirectory.appendingPathComponent("aurora-tests-\(UUID().uuidString)", isDirectory: true)
        home = sandbox.appendingPathComponent("home", isDirectory: true)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        engine = try EngineFactory.makeEngine(
            home: home,
            root: sandbox.appendingPathComponent("root"),
            database: sandbox.appendingPathComponent("db/history.sqlite")
        )
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: sandbox)
    }

    @discardableResult
    func write(_ rel: String, bytes: Int, under base: URL? = nil) throws -> URL {
        let url = (base ?? home).appendingPathComponent(rel)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(repeating: 0x5A, count: bytes).write(to: url)
        return url
    }

    func testSmartScanSelectionCleanupAndRestore() async throws {
        try write("Library/Caches/com.example.editor/blob", bytes: 40_000)
        try write("Library/Caches/com.apple.Spotlight/index", bytes: 10_000)
        try write("Library/Keychains/login.keychain-db", bytes: 1_000)
        try write("Documents/Thesis.docx", bytes: 5_000)

        let op = BackgroundOperation()
        let engine = self.engine!
        let report = try await op.run { try engine.smartScan(cancel: $0.cancel, progress: $0.progress) }

        XCTAssertTrue(report.items.contains { $0.path.hasSuffix("com.example.editor") })
        XCTAssertFalse(report.items.contains { $0.path.contains("Keychains") })
        XCTAssertFalse(report.items.contains { $0.path.contains("Documents") })
        XCTAssertGreaterThan(report.estimatedReclaimableBytes, 0)
        XCTAssertFalse(report.insights.isEmpty)

        var selection = CleanupSelection(items: report.items)
        let editor = try XCTUnwrap(report.items.first { $0.path.hasSuffix("com.example.editor") })
        let apple = try XCTUnwrap(report.items.first { $0.path.hasSuffix("com.apple.Spotlight") })
        XCTAssertTrue(selection.isSelected(editor), "green items are preselected")
        XCTAssertFalse(selection.isSelected(apple), "yellow items are never preselected")

        let trash = sandbox.appendingPathComponent("Trash")
        let cleanup = try engine.executeCleanup(
            kind: "smart-scan", title: "Smart Scan",
            requests: selection.requests(),
            trasher: folderTrasher(folder: trash.path),
            cancel: CancelToken()
        )
        XCTAssertEqual(cleanup.trashedCount, 1)
        XCTAssertFalse(FileManager.default.fileExists(atPath: editor.path))
        selection.remove(paths: [editor.path])
        XCTAssertTrue(selection.selected.isEmpty)

        let history = try engine.history(limit: 10)
        XCTAssertEqual(history.first?.trashedCount, 1)
        let items = try engine.transactionItems(transactionId: cleanup.transactionId)
        XCTAssertEqual(items.first?.restorable, true)

        let restored = try engine.restore(transactionId: cleanup.transactionId, itemIds: nil)
        XCTAssertEqual(restored.first?.restored, true)
        XCTAssertTrue(FileManager.default.fileExists(atPath: editor.path + "/blob"))
    }

    func testEngineRefusesProtectedPathsEvenWithForgedRequest() throws {
        let kc = try write("Library/Keychains/login.keychain-db", bytes: 100)
        let forged = CleanupRequest(
            path: kc.path,
            identity: nil,
            proposedRisk: .green,
            category: .userCache,
            ruleId: "forged",
            userConfirmed: true,
            logicalBytes: 100,
            allocatedBytes: 4096
        )
        let report = try engine.executeCleanup(kind: "t", title: "t", requests: [forged],
                                               trasher: folderTrasher(folder: sandbox.appendingPathComponent("T").path),
                                               cancel: CancelToken())
        XCTAssertEqual(report.trashedCount, 0)
        XCTAssertTrue(FileManager.default.fileExists(atPath: kc.path))
        let verdict = engine.evaluate(path: kc.path, proposed: .green)
        XCTAssertEqual(verdict.risk, .red)
        XCTAssertFalse(verdict.eligible)
        XCTAssertNotNil(engine.preflight(request: forged))
    }

    func testYellowItemsNeedExplicitChoice() throws {
        let doc = try write("Downloads/old-installer.dmg", bytes: 2_000)
        let old = Date().addingTimeInterval(-40 * 86_400)
        try FileManager.default.setAttributes([.modificationDate: old], ofItemAtPath: doc.path)
        let report = try engine.scanRules(ruleIds: ["old-installers"], cancel: CancelToken(), progress: ProgressTracker())
        let item = try XCTUnwrap(report.items.first)
        XCTAssertEqual(item.risk, .yellow)
        var sel = CleanupSelection(items: report.items)
        XCTAssertTrue(sel.selected.isEmpty)
        XCTAssertTrue(sel.toggle(item))
        XCTAssertEqual(sel.requests().first?.userConfirmed, true)
    }

    func testRedItemsCannotBeSelected() {
        let red = ScanItem(path: "/System/x", name: "x", size: SizeInfo(logical: 1, allocated: 1, fileCount: 1, dirCount: 0, unreadable: 0),
                           modifiedSecs: 0, category: .other, ruleId: "r", ownerApp: nil, risk: .red, recommendation: .keep,
                           explanation: "", safetyNotes: [], regenerable: false, trashEligible: false, accessible: true, identity: nil)
        var sel = CleanupSelection(items: [red])
        XCTAssertFalse(sel.toggle(red))
        XCTAssertTrue(sel.selected.isEmpty)
    }

    func testStorageAnalysisAndDuplicates() async throws {
        let payload = Data((0..<300_000).map { UInt8($0 % 251) })
        let a = home.appendingPathComponent("Pictures/a.raw")
        let b = home.appendingPathComponent("Downloads/a copy.raw")
        for u in [a, b] {
            try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
            try payload.write(to: u)
        }
        try write("Movies/clip.mov", bytes: 900_000)

        let analysis = try engine.analyze(root: home.path, exclude: [], cancel: CancelToken(), progress: ProgressTracker())
        XCTAssertGreaterThanOrEqual(analysis.root().size.logical, 1_500_000)
        XCTAssertEqual(analysis.children(id: 0, limit: 10).first?.name, "Movies")
        XCTAssertEqual(analysis.largestFiles(limit: 1).first?.kind, .video)

        let dupes = try engine.findDuplicates(options: DuplicateOptions(roots: [home.path], minSize: 1, includeHidden: false, includePackageContents: false, exclude: []),
                                              cancel: CancelToken(), progress: ProgressTracker())
        XCTAssertEqual(dupes.groups.count, 1)
        let group = try XCTUnwrap(dupes.groups.first)
        XCTAssertTrue(group.files[Int(group.keepIndex)].path.hasSuffix("Pictures/a.raw"))
        XCTAssertFalse(duplicateSelectionKeepsCopy(group: group, selectedPaths: group.files.map(\.path)))
        XCTAssertTrue(duplicateSelectionKeepsCopy(group: group, selectedPaths: [b.path]))
    }

    func testCancellationSurfacesAsCancellationError() async throws {
        for i in 0..<200 { try write("Library/Caches/app\(i)/f", bytes: 10) }
        let op = BackgroundOperation()
        op.requestCancel()
        let engine = self.engine!
        do {
            _ = try await op.run { try engine.smartScan(cancel: $0.cancel, progress: $0.progress) }
            XCTFail("expected cancellation")
        } catch is CancellationError {
            // expected
        }
    }

    func testSystemSampleAndFormatting() {
        let s = engine.systemSample(topProcesses: 3)
        XCTAssertGreaterThan(s.memoryTotal, 0)
        XCTAssertLessThanOrEqual(s.processes.count, 3)
        XCTAssertEqual(Formatting.bytes(UInt64(1_500)), "1.5 KB")
        XCTAssertEqual(Risk.red.title, "Protected")
        XCTAssertEqual(ItemCategory.browserCache.title, "Browser Caches")
    }
}
