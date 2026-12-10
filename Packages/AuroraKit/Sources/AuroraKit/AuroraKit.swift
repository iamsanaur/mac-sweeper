// AuroraKit: the Swift-side service layer over the Rust engine.
//
// Everything here is UI-free and compiles on macOS and Linux, so it is
// covered by `swift test` in CI. SwiftUI lives in the App target.

@_exported import AuroraFFI
import Foundation

public enum AuroraKitInfo {
    public static let version = "0.1.0"
}
