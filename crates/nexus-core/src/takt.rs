use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaktProposal {
    pub operation_template_key: String, // pl. "FBEDB01000000380A:30" vagy művelet ID
    pub proposal_kind: String,          // "UNIT_TAKT" | "SMED_SETUP"
    pub configured_sec_per_unit: f64,
    pub learned_sec_per_unit: f64,
    pub deviation_percent: f64,
    pub sample_count: usize,
    pub status: String, // "PENDING_APPROVAL", "APPROVED", "REJECTED"
}

/// Kiértékeli a lejelentésekből származó nettó darabidőket (szünet, állásidő és SMED nélkül).
/// IQR + 10%-os trimmelt átlag alapú kiugróérték-szűrést alkalmaz.
/// Ha az eltérés meghaladja a küszöböt (pl. 10%), jóváhagyásra váró javaslatot ad vissza.
pub fn evaluate_takt_learning(
    operation_template_key: String,
    proposal_kind: &str,
    configured_sec: f64,
    mut net_sec_samples: Vec<f64>,
    min_samples: usize,
    threshold_pct: f64,
) -> Option<TaktProposal> {
    net_sec_samples.retain(|v| v.is_finite() && *v > 0.0);
    if net_sec_samples.len() < min_samples || configured_sec <= 0.0 {
        return None;
    }

    net_sec_samples.sort_by(|a, b| a.total_cmp(b));

    // 1. IQR outlier-szűrés (ha legalább 8 minta van)
    let filtered = if net_sec_samples.len() >= 8 {
        let q1 = percentile(&net_sec_samples, 0.25);
        let q3 = percentile(&net_sec_samples, 0.75);
        let iqr = q3 - q1;
        let low = q1 - 1.5 * iqr;
        let high = q3 + 1.5 * iqr;
        let kept: Vec<f64> = net_sec_samples
            .iter()
            .copied()
            .filter(|v| *v >= low && *v <= high)
            .collect();
        if kept.len() >= min_samples.min(4) {
            kept
        } else {
            net_sec_samples.clone()
        }
    } else {
        net_sec_samples.clone()
    };

    // 2. Alsó/felső 10% trimmelt átlag
    let trim = ((filtered.len() as f64) * 0.10).floor() as usize;
    let trimmed = if filtered.len() > trim * 2 {
        &filtered[trim..filtered.len() - trim]
    } else {
        &filtered[..]
    };

    if trimmed.is_empty() {
        return None;
    }

    let learned = trimmed.iter().sum::<f64>() / trimmed.len() as f64;
    let deviation_pct = ((learned - configured_sec) / configured_sec) * 100.0;

    if deviation_pct.abs() >= threshold_pct {
        Some(TaktProposal {
            operation_template_key,
            proposal_kind: proposal_kind.to_string(),
            configured_sec_per_unit: (configured_sec * 100.0).round() / 100.0,
            learned_sec_per_unit: (learned * 100.0).round() / 100.0,
            deviation_percent: (deviation_pct * 10.0).round() / 10.0,
            sample_count: net_sec_samples.len(),
            status: "PENDING_APPROVAL".to_string(),
        })
    } else {
        None
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = p * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let frac = idx - lo as f64;
        sorted[lo] * (1.0 - frac) + sorted[hi] * frac
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_faster_takt_ignoring_outliers() {
        // Configured 120s, actual ~96s, with two huge outliers (forgotten stop)
        let samples = vec![95.0, 96.0, 94.0, 98.0, 97.0, 95.5, 96.5, 95.0, 97.0, 96.0, 420.0, 12.0];
        let prop = evaluate_takt_learning(
            "FBEDB01000000380A:30".into(),
            "UNIT_TAKT",
            120.0,
            samples,
            5,
            10.0,
        )
        .expect("Should generate proposal");
        assert!(prop.learned_sec_per_unit > 94.0 && prop.learned_sec_per_unit < 98.0);
        assert!(prop.deviation_percent < -15.0);
        assert_eq!(prop.status, "PENDING_APPROVAL");
    }

    #[test]
    fn no_proposal_within_threshold() {
        let samples = vec![118.0, 121.0, 119.0, 122.0, 120.0, 121.0];
        let prop = evaluate_takt_learning("OP:10".into(), "UNIT_TAKT", 120.0, samples, 5, 10.0);
        assert!(prop.is_none());
    }
}
