import Foundation
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// Squarified treemap layout (Bruls, Huizing & van Wijk, 2000).
/// Pure and deterministic, so it is unit-tested independently of SwiftUI.
public enum TreemapLayout {
    /// Returns one rectangle per value, in the same order as `values`.
    /// Zero or negative values get an empty rectangle.
    public static func layout(values: [Double], in rect: CGRect) -> [CGRect] {
        var result = Array(repeating: CGRect.zero, count: values.count)
        let total = values.reduce(0) { $0 + max($1, 0) }
        guard total > 0, rect.width > 0, rect.height > 0 else { return result }
        let scale = Double(rect.width * rect.height) / total
        let order = values.indices.filter { values[$0] > 0 }.sorted { values[$0] > values[$1] }
        var remaining = rect
        var row: [Int] = []

        func worst(_ row: [Int], side: Double) -> Double {
            let areas = row.map { values[$0] * scale }
            let sum = areas.reduce(0, +)
            guard let mx = areas.max(), let mn = areas.min(), sum > 0, mn > 0 else { return .infinity }
            let s2 = side * side
            return max(s2 * mx / (sum * sum), (sum * sum) / (s2 * mn))
        }

        func place(_ row: [Int]) {
            let areas = row.map { values[$0] * scale }
            let sum = areas.reduce(0, +)
            if remaining.width >= remaining.height {
                let w = sum / Double(remaining.height)
                var y = Double(remaining.minY)
                for (i, idx) in row.enumerated() {
                    let h = areas[i] / w
                    result[idx] = CGRect(x: Double(remaining.minX), y: y, width: w, height: h)
                    y += h
                }
                remaining = CGRect(x: Double(remaining.minX) + w, y: Double(remaining.minY), width: max(0, Double(remaining.width) - w), height: Double(remaining.height))
            } else {
                let h = sum / Double(remaining.width)
                var x = Double(remaining.minX)
                for (i, idx) in row.enumerated() {
                    let w = areas[i] / h
                    result[idx] = CGRect(x: x, y: Double(remaining.minY), width: w, height: h)
                    x += w
                }
                remaining = CGRect(x: Double(remaining.minX), y: Double(remaining.minY) + h, width: Double(remaining.width), height: max(0, Double(remaining.height) - h))
            }
        }

        for idx in order {
            let side = Double(min(remaining.width, remaining.height))
            if row.isEmpty || worst(row + [idx], side: side) <= worst(row, side: side) {
                row.append(idx)
            } else {
                place(row)
                row = [idx]
            }
        }
        if !row.isEmpty { place(row) }
        return result
    }
}
