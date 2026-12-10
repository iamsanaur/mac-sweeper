import AppKit
import SwiftUI
import AuroraKit

/// AURORA design tokens. Every color adapts to light and dark appearance.
enum Theme {
    enum Spacing {
        static let xxs: CGFloat = 4
        static let xs: CGFloat = 8
        static let sm: CGFloat = 12
        static let md: CGFloat = 16
        static let lg: CGFloat = 24
        static let xl: CGFloat = 32
        static let xxl: CGFloat = 48
        /// Horizontal page margin.
        static let page: CGFloat = 28
    }

    enum Radius {
        static let sm: CGFloat = 6
        static let md: CGFloat = 10
        static let lg: CGFloat = 14
    }

    enum Layout {
        /// Content column used by text-heavy pages.
        static let readableWidth: CGFloat = 760
        static let sidebarMin: CGFloat = 210
        static let inspectorWidth: CGFloat = 320
    }

    enum Palette {
        // Brand: blue → violet → cyan, used sparingly (progress, brand mark, key figures).
        static let blue = Color.dynamic(light: .init(srgbRed: 0.25, green: 0.43, blue: 0.95, alpha: 1), dark: .init(srgbRed: 0.40, green: 0.58, blue: 1.00, alpha: 1))
        static let violet = Color.dynamic(light: .init(srgbRed: 0.49, green: 0.33, blue: 0.93, alpha: 1), dark: .init(srgbRed: 0.65, green: 0.52, blue: 1.00, alpha: 1))
        static let cyan = Color.dynamic(light: .init(srgbRed: 0.05, green: 0.62, blue: 0.78, alpha: 1), dark: .init(srgbRed: 0.33, green: 0.85, blue: 0.95, alpha: 1))

        static var brandGradient: LinearGradient {
            LinearGradient(colors: [blue, violet, cyan], startPoint: .leading, endPoint: .trailing)
        }

        static var brandAngular: AngularGradient {
            AngularGradient(colors: [blue, violet, cyan, blue], center: .center)
        }

        // Risk
        static let safe = Color.dynamic(light: .init(srgbRed: 0.13, green: 0.59, blue: 0.40, alpha: 1), dark: .init(srgbRed: 0.36, green: 0.82, blue: 0.58, alpha: 1))
        static let review = Color.dynamic(light: .init(srgbRed: 0.80, green: 0.52, blue: 0.04, alpha: 1), dark: .init(srgbRed: 0.98, green: 0.75, blue: 0.30, alpha: 1))
        static let protected = Color.dynamic(light: .init(srgbRed: 0.80, green: 0.22, blue: 0.24, alpha: 1), dark: .init(srgbRed: 1.00, green: 0.47, blue: 0.47, alpha: 1))

        // Surfaces: a graphite tone in dark mode, near-white in light mode.
        static let canvas = Color.dynamic(light: .init(srgbRed: 0.965, green: 0.965, blue: 0.975, alpha: 1), dark: .init(srgbRed: 0.105, green: 0.108, blue: 0.122, alpha: 1))
        static let surface = Color.dynamic(light: .white, dark: .init(srgbRed: 0.145, green: 0.149, blue: 0.166, alpha: 1))
        static let surfaceRaised = Color.dynamic(light: .init(srgbRed: 0.985, green: 0.985, blue: 0.99, alpha: 1), dark: .init(srgbRed: 0.18, green: 0.184, blue: 0.204, alpha: 1))
        static let hairline = Color.dynamic(light: .init(white: 0, alpha: 0.08), dark: .init(white: 1, alpha: 0.08))
        static let track = Color.dynamic(light: .init(white: 0, alpha: 0.06), dark: .init(white: 1, alpha: 0.08))

        /// Categorical palette for charts (distinguishable in both appearances).
        static let series: [Color] = [blue, violet, cyan, safe, review,
                                      Color.dynamic(light: .init(srgbRed: 0.86, green: 0.35, blue: 0.60, alpha: 1), dark: .init(srgbRed: 0.98, green: 0.55, blue: 0.76, alpha: 1)),
                                      Color.dynamic(light: .init(srgbRed: 0.45, green: 0.47, blue: 0.53, alpha: 1), dark: .init(srgbRed: 0.62, green: 0.64, blue: 0.70, alpha: 1)),
                                      Color.dynamic(light: .init(srgbRed: 0.35, green: 0.55, blue: 0.20, alpha: 1), dark: .init(srgbRed: 0.60, green: 0.80, blue: 0.42, alpha: 1)),
                                      Color.dynamic(light: .init(srgbRed: 0.65, green: 0.40, blue: 0.25, alpha: 1), dark: .init(srgbRed: 0.85, green: 0.62, blue: 0.45, alpha: 1))]

        static func color(for risk: Risk) -> Color {
            switch risk {
            case .green: safe
            case .yellow: review
            case .red: protected
            }
        }
    }

    enum Typography {
        static let pageTitle = Font.system(size: 26, weight: .semibold, design: .default)
        static let sectionTitle = Font.system(size: 15, weight: .semibold)
        static let heroFigure = Font.system(size: 44, weight: .semibold, design: .rounded).monospacedDigit()
        static let figure = Font.system(size: 22, weight: .semibold, design: .rounded).monospacedDigit()
        static let smallFigure = Font.system(size: 15, weight: .semibold, design: .rounded).monospacedDigit()
        static let label = Font.system(size: 12, weight: .medium)
        static let caption = Font.system(size: 11)
        static let body = Font.system(size: 13)
        static let mono = Font.system(size: 11, design: .monospaced)
    }

    enum Motion {
        static let standard = Animation.smooth(duration: 0.35)
        static let quick = Animation.smooth(duration: 0.2)
    }
}

extension Color {
    static func dynamic(light: NSColor, dark: NSColor) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .vibrantDark, .accessibilityHighContrastDarkAqua, .accessibilityHighContrastVibrantDark]) != nil ? dark : light
        })
    }
}
