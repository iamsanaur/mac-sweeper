//! The explanation layer ("AURORA Insight").
//!
//! Deterministic and local. It turns scan results into plain-language
//! insights and per-item explanations. It has **no** authority over cleanup:
//! eligibility comes only from the safety policy. An optional external
//! language model (not implemented) could only rephrase this output.

use crate::model::*;
use serde::Serialize;

pub fn format_bytes(b: u64) -> String {
    // Decimal units, matching Finder and "About This Mac".
    const U: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    if b < 1000 {
        return format!("{b} bytes");
    }
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if v >= 100.0 { format!("{v:.0} {}", U[i]) } else { format!("{v:.1} {}", U[i]) }
}

pub fn format_age_days(days: i64) -> String {
    match days {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        2..=13 => format!("{days} days ago"),
        14..=59 => format!("{} weeks ago", days / 7),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Insight {
    pub title: String,
    pub detail: String,
    /// A stable key the UI uses to route the "Review" action.
    pub action: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemExplanation {
    pub what: String,
    pub why_listed: String,
    pub regenerable: String,
    pub if_removed: String,
    pub safest_action: String,
}

pub fn explain_item(item: &ScanItem) -> ItemExplanation {
    let what = format!("{} — {} in {} file(s).", item.category.title(), format_bytes(item.size.allocated), item.size.file_count);
    let regenerable = if item.regenerable {
        "Yes. The app or tool that created it rebuilds it automatically when needed.".to_string()
    } else {
        "No. If you remove it, it will not come back on its own.".to_string()
    };
    let if_removed = match item.risk {
        Risk::Green => "The item goes to the Trash. The owning app may run slower the first time while it rebuilds the data. You can put it back from AURORA's History or Finder until you empty the Trash.".to_string(),
        Risk::Yellow => "The item goes to the Trash. Because it may contain data that isn't rebuilt automatically, check it first — use Reveal in Finder or Quick Look. You can restore it until the Trash is emptied.".to_string(),
        Risk::Red => "AURORA will not remove this item.".to_string(),
    };
    let safest_action = match item.recommendation {
        Recommendation::MoveToTrash => "Move to Trash (preselected).".to_string(),
        Recommendation::Review => "Inspect it, then decide. Not selected by default.".to_string(),
        Recommendation::Keep => "Keep it.".to_string(),
    };
    let mut why = item.explanation.clone();
    for n in &item.safety_notes {
        why.push(' ');
        why.push_str(n);
    }
    ItemExplanation { what, why_listed: why, regenerable, if_removed, safest_action }
}

/// Headline insights for a Smart Scan, largest opportunity first.
pub fn insights(report: &ScanReport) -> Vec<Insight> {
    let mut out = Vec::new();
    let total: u64 = report.items.iter().map(|i| i.size.allocated).sum();
    if total == 0 {
        return out;
    }
    let dev: u64 = report
        .items
        .iter()
        .filter(|i| matches!(i.category, Category::DeveloperCache | Category::DeveloperBuildArtifact | Category::DeveloperDependencies | Category::DeveloperEnvironment))
        .map(|i| i.size.allocated)
        .sum();
    if dev > 0 && dev * 4 >= total {
        out.push(Insight {
            title: format!("Developer data is {}% of what was found", dev * 100 / total),
            detail: format!("{} of build products, caches and dependencies. Most of it is rebuilt automatically by your tools.", format_bytes(dev)),
            action: "developer".into(),
            bytes: dev,
        });
    }
    if report.estimated_reclaimable_bytes > 0 {
        out.push(Insight {
            title: format!("{} is safe to clean", format_bytes(report.estimated_reclaimable_bytes)),
            detail: "These items are regenerable caches and logs matched by validated rules. They are preselected; everything else needs your review.".into(),
            action: "smart-scan".into(),
            bytes: report.estimated_reclaimable_bytes,
        });
    }
    let review: u64 = report.items.iter().filter(|i| i.recommendation == Recommendation::Review).map(|i| i.size.allocated).sum();
    if review > 0 {
        out.push(Insight {
            title: format!("{} needs your review", format_bytes(review)),
            detail: "Installers, archives, app data and other items AURORA can't prove are disposable. Nothing here is selected unless you choose it.".into(),
            action: "review".into(),
            bytes: review,
        });
    }
    if let Some(big) = report.items.iter().filter(|i| i.trash_eligible).max_by_key(|i| i.size.allocated) {
        if big.size.allocated * 5 >= total && big.size.allocated > 500_000_000 {
            out.push(Insight {
                title: format!("“{}” alone is {}", big.name, format_bytes(big.size.allocated)),
                detail: big.explanation.clone(),
                action: format!("item:{}", big.path.display()),
                bytes: big.size.allocated,
            });
        }
    }
    if !report.inaccessible_locations.is_empty() {
        out.push(Insight {
            title: format!("{} location(s) could not be scanned", report.inaccessible_locations.len()),
            detail: "macOS privacy protection blocked access. Granting Full Disk Access lets AURORA see them; results are otherwise incomplete.".into(),
            action: "permissions".into(),
            bytes: 0,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(format_bytes(999), "999 bytes");
        assert_eq!(format_bytes(1_500), "1.5 KB");
        assert_eq!(format_bytes(123_000_000_000), "123 GB");
        assert_eq!(format_age_days(1), "yesterday");
        assert_eq!(format_age_days(400), "13 months ago");
        assert_eq!(format_age_days(800), "2 years ago");
    }
}
