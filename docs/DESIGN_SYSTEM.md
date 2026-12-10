# Design system

Source of truth: `App/Aurora/DesignSystem/Tokens.swift` and `Components.swift`.

## Principles

1. **Native first.** Standard `NavigationSplitView`, sidebar, toolbar, `Table`, inspector, `Settings` scene, SF Symbols and system fonts. AURORA should feel like part of macOS, not a skin on top of it.
2. **Calm, not alarming.** No red "danger" counters, no fake urgency, no score that drops to make you click. Figures are factual: bytes on disk, counts, ages.
3. **Explain before acting.** Every item shows what it is, why it was found, and its risk. Destructive buttons say exactly what will happen: "Move 12 Items to Trash".
4. **Colour carries meaning only in risk.** Green, amber and red are reserved for Safe, Review and Protected. Brand colours are for figures and charts.

## Colour

All colours are dynamic, with separate light and dark values.

| Token | Use |
|-------|-----|
| `blue`, `violet`, `cyan` | Brand. Used in the gradient (`brandGradient`, `brandAngular`) for the capacity ring, hero figures and the primary button |
| `safe` (green) | Green risk badge, success notices |
| `review` (amber) | Yellow risk badge, warnings |
| `protected` (red) | Red risk badge, failures |
| `canvas` | Window background behind panels |
| `surface`, `surfaceRaised` | Panels and raised elements |
| `hairline` | 1 pt panel borders and dividers |
| `track` | Empty part of bars and rings |
| `series` | Ordered categorical palette for charts (kinds, ages, treemap) |

Risk is never shown by colour alone. Badges pair colour with a symbol and a
label (`checkmark.shield`, `exclamationmark.triangle`, `lock`).

## Typography

System font (SF Pro). Figures use the rounded design with monospaced digits,
so counts don't jitter as they update.

| Token | Spec |
|-------|------|
| `pageTitle` | 26 semibold |
| `sectionTitle` | 15 semibold |
| `heroFigure` | 44 semibold rounded, monospaced digits |
| `figure` | 22 semibold rounded |
| `smallFigure` | 15 semibold rounded |
| `body` | 13 |
| `label` | 12 medium |
| `caption` | 11 |
| `mono` | 11 monospaced (paths) |

## Spacing, radius and layout

- Spacing scale: 4, 8, 12, 16, 24, 32, 48. Page margin 28.
- Radii: 6 (controls), 10 (panels), 14 (hero).
- Readable width 760. Sidebar minimum 210. Inspector 320.

## Motion

- `standard`: smooth, 0.35 s. `quick`: smooth, 0.2 s.
- Animations convey state changes only (ring fill, progress, rows appearing).
- Respect Reduce Motion.

## Components

| Component | Purpose |
|-----------|---------|
| `PageHeader` | Title, subtitle, trailing actions |
| `Panel` | Rounded surface with hairline border |
| `SectionTitle` | Section heading with optional accessory |
| `StatBlock` | Label plus figure plus caption |
| `RiskBadge` | Safe, Review or Protected, with symbol and text |
| `CapacityBar` | Segmented bar with legend (`LegendDot`) |
| `AuroraRing` | Gradient capacity or progress ring |
| `ScanProgressPanel` | Live counters (files, bytes, current folder) and a Cancel button |
| `InlineNotice` | Info, success or warning message with optional action |
| `.brand` button style | The single primary action on a page |

## Iconography

- SF Symbols throughout. Each category has a symbol (`Category.symbolName`).
- The app icon is a graphite squircle with a blue-to-violet-to-cyan arc and a four-point sparkle. It represents a scan sweeping the disk.

## Voice

- Plain and specific: "Moved 12 items (1.4 GB) to the Trash. Empty the Trash to reclaim the space."
- Never "cleaned", "optimized" or "boosted" unless something was actually moved.
- Say what AURORA can't do: "This folder needs Full Disk Access", not silence.
