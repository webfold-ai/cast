//! Bounded, caller-unit forecast and genuinely held-out evaluation contracts.
//!
//! The engine callback sees only the observed prefix at each origin. This module
//! does not implement a model, select features on evaluation labels, or perform IO.

/// Initial native sandbox limits; not a measured production service budget.
pub const MAX_HISTORY: usize = 2048;
/// Maximum requested forecast steps in the bounded caller profile.
pub const MAX_HORIZON: usize = 32;
/// Maximum seasonal period in samples in the bounded caller profile.
pub const MAX_SEASON: usize = 128;
/// Maximum independently refitted, non-overlapping evaluation windows.
pub const MAX_WINDOWS: usize = 4;

// MomentAccum folds fourth powers in raw units; leave ample finite headroom
// for all admitted points, rather than silently normalizing a damaged input.
const MAX_ABS: f64 = 1.0e50;

/// An input or execution that cannot produce the documented finite result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForecastError {
    /// Empty, short, excessive or inconsistent dimensions.
    InvalidDimensions,
    /// Non-finite or outside the bounded numeric profile.
    InvalidObservation,
    /// Engine did not return exactly the requested finite horizon.
    InvalidPrediction,
}

impl std::fmt::Display for ForecastError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidDimensions => "invalid forecast dimensions",
            Self::InvalidObservation => "invalid or out-of-profile observation",
            Self::InvalidPrediction => "engine did not produce a finite requested horizon",
        })
    }
}

impl std::error::Error for ForecastError {}

/// Point forecast and a seasonal-naive comparator in the input units.
#[derive(Clone, Debug)]
pub struct CheckedForecast<H> {
    /// Engine-selected head.
    pub head: H,
    /// Number of observations seen by the fitted engine.
    pub observations: usize,
    /// Point forecasts in caller units.
    pub prediction: Vec<f64>,
    /// Repeated last observed complete season in caller units.
    pub seasonal_naive: Vec<f64>,
}

/// One rolling-origin evaluation, refitted only on the prefix at this origin.
#[derive(Clone, Debug)]
pub struct HeldOutWindow<H> {
    /// Exclusive training-prefix end, in source sample ordinals.
    pub origin: usize,
    /// Forecast and baseline generated from the observed prefix.
    pub forecast: CheckedForecast<H>,
    /// Absolute error averaged over the unseen horizon, in caller units.
    pub mae: f64,
    /// Seasonal-naive error on the identical horizon, in caller units.
    pub naive_mae: f64,
}

/// Bounded, non-overlapping test windows. Training prefixes grow with time.
#[derive(Clone, Debug)]
pub struct HeldOutBacktest<H> {
    /// All requested windows, in increasing source order; none silently skipped.
    pub windows: Vec<HeldOutWindow<H>>,
    /// Equal-weight mean window MAE, in caller units.
    pub mae: f64,
    /// Equal-weight mean comparator MAE, in caller units.
    pub naive_mae: f64,
    /// Fraction of windows where the selected head beat seasonal naive.
    pub win_rate: f64,
}

pub(crate) fn validate_history(
    history: &[f64],
    season: usize,
    horizon: usize,
) -> Result<(), ForecastError> {
    if !(1..=MAX_SEASON).contains(&season)
        || !(1..=MAX_HORIZON).contains(&horizon)
        || history.len() > MAX_HISTORY
        || history.len() < minimum_prefix(season, horizon)
    {
        return Err(ForecastError::InvalidDimensions);
    }
    if history.iter().any(|v| !v.is_finite() || v.abs() > MAX_ABS) {
        return Err(ForecastError::InvalidObservation);
    }
    Ok(())
}

fn minimum_prefix(season: usize, horizon: usize) -> usize {
    // The Foundation routing screen runs with this much observed history.
    (season + 2 * horizon).max(8)
}

fn checked_output<H>(
    observed: &[f64],
    season: usize,
    horizon: usize,
    head: H,
    prediction: Vec<f64>,
) -> Result<CheckedForecast<H>, ForecastError> {
    if prediction.len() != horizon || prediction.iter().any(|v| !v.is_finite()) {
        return Err(ForecastError::InvalidPrediction);
    }
    let season_start = observed.len() - season;
    let seasonal_naive = (0..horizon)
        .map(|step| observed[season_start + step % season])
        .collect();
    Ok(CheckedForecast {
        head,
        observations: observed.len(),
        prediction,
        seasonal_naive,
    })
}

pub(crate) fn forecast_with<H>(
    history: &[f64],
    season: usize,
    horizon: usize,
    mut predict: impl FnMut(&[f64], usize, usize) -> (H, Vec<f64>),
) -> Result<CheckedForecast<H>, ForecastError> {
    validate_history(history, season, horizon)?;
    let (head, predictions) = predict(history, season, horizon);
    checked_output(history, season, horizon, head, predictions)
}

fn mean_error(prediction: &[f64], truth: &[f64]) -> Result<f64, ForecastError> {
    let denom = truth.len() as f64;
    let error = prediction
        .iter()
        .zip(truth)
        .map(|(pred, actual)| (pred - actual).abs() / denom)
        .sum::<f64>();
    if error.is_finite() {
        Ok(error)
    } else {
        Err(ForecastError::InvalidPrediction)
    }
}

pub(crate) fn walk_forward_with<H>(
    history: &[f64],
    season: usize,
    horizon: usize,
    first_origin: usize,
    stride: usize,
    windows: usize,
    mut predict: impl FnMut(&[f64], usize, usize) -> (H, Vec<f64>),
) -> Result<HeldOutBacktest<H>, ForecastError> {
    validate_history(history, season, horizon)?;
    if first_origin < minimum_prefix(season, horizon)
        || stride < horizon
        || !(1..=MAX_WINDOWS).contains(&windows)
    {
        return Err(ForecastError::InvalidDimensions);
    }
    let last_end = (windows - 1)
        .checked_mul(stride)
        .and_then(|delta| first_origin.checked_add(delta))
        .and_then(|last| last.checked_add(horizon))
        .ok_or(ForecastError::InvalidDimensions)?;
    if last_end > history.len() {
        return Err(ForecastError::InvalidDimensions);
    }

    let mut results = Vec::with_capacity(windows);
    let mut wins = 0;
    let mut mae = 0.0;
    let mut naive = 0.0;
    for index in 0..windows {
        let origin = first_origin + index * stride;
        // The predictor (including all normalization and model selection) is
        // invoked before future truth is sliced. The same-prefix baseline
        // never reads a point at or after the origin.
        let observed = &history[..origin];
        let (head, predictions) = predict(observed, season, horizon);
        let forecast = checked_output(observed, season, horizon, head, predictions)?;
        let truth = &history[origin..origin + horizon];
        let m = mean_error(&forecast.prediction, truth)?;
        let n = mean_error(&forecast.seasonal_naive, truth)?;
        mae += m / windows as f64;
        naive += n / windows as f64;
        wins += usize::from(m < n);
        results.push(HeldOutWindow {
            origin,
            forecast,
            mae: m,
            naive_mae: n,
        });
    }
    if !mae.is_finite() || !naive.is_finite() {
        return Err(ForecastError::InvalidPrediction);
    }
    Ok(HeldOutBacktest {
        windows: results,
        mae,
        naive_mae: naive,
        win_rate: wins as f64 / windows as f64,
    })
}

// Point-head screening MAE is in standardized z units. Convert its approximate
// Gaussian residual scale back with the same sd as the forecast's de-normalizer.
pub(crate) fn caller_interval_sigma(normalized_mae: Option<f64>, sd: f64) -> f64 {
    normalized_mae.map_or(sd * 0.5, |mae| sd * (mae * 1.2533))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn residual_band_scales_in_caller_units() {
        for sd in [0.2, 1.0, 100.0] {
            let sigma = caller_interval_sigma(Some(0.4), sd);
            assert!((sigma / sd - 0.4 * 1.2533).abs() < 1e-12);
            assert_eq!(caller_interval_sigma(None, sd), sd * 0.5);
        }
    }

    #[test]
    fn forecast_passes_only_supplied_points_and_same_prefix_baseline() {
        let history: Vec<f64> = (1..=12).map(f64::from).collect();
        let result = forecast_with(&history, 3, 4, |prefix, season, horizon| {
            assert_eq!(prefix, history);
            assert_eq!((season, horizon), (3, 4));
            ("fixture", vec![12.0; horizon])
        })
        .unwrap();
        assert_eq!(result.observations, 12);
        assert_eq!(result.seasonal_naive, vec![10.0, 11.0, 12.0, 10.0]);
    }

    #[test]
    fn held_out_windows_refit_prefix_and_never_read_future_truth() {
        let history: Vec<f64> = (1..=32).map(f64::from).collect();
        let mut starts = Vec::new();
        let fit = |prefix: &[f64], _: usize, h: usize| {
            starts.push(prefix.len());
            assert_eq!(prefix, &history[..prefix.len()]);
            ("fixture", vec![prefix[prefix.len() - 1]; h])
        };
        let result = walk_forward_with(&history, 3, 2, 12, 4, 3, fit).unwrap();
        assert_eq!(starts, vec![12, 16, 20]);
        assert_eq!(
            result.windows.iter().map(|w| w.origin).collect::<Vec<_>>(),
            starts
        );
        assert_eq!(result.mae, 1.5);
        assert_eq!(result.naive_mae, 3.0);
        assert_eq!(result.win_rate, 1.0);
        let mut changed = history.clone();
        changed[12] = 10_000.0;
        let replay = walk_forward_with(&changed, 3, 2, 12, 4, 3, |prefix, _, h| {
            ("fixture", vec![prefix[prefix.len() - 1]; h])
        })
        .unwrap();
        assert_eq!(
            result.windows[0].forecast.prediction,
            replay.windows[0].forecast.prediction
        );
        assert_ne!(result.windows[0].mae, replay.windows[0].mae);
    }

    #[test]
    fn refuses_invalid_observations_and_overlapping_or_excess_windows_before_fitting() {
        let h = vec![1.0; 32];
        let never = |_: &[f64], _: usize, _: usize| -> ((), Vec<f64>) { panic!("not admitted") };
        for (origin, stride, windows) in [
            (4, 2, 1),
            (12, 1, 2),
            (12, 2, 5),
            (32, 2, 1),
            (12, usize::MAX, 3),
        ] {
            assert!(matches!(
                walk_forward_with(&h, 3, 2, origin, stride, windows, never),
                Err(ForecastError::InvalidDimensions)
            ));
        }
        let mut damaged = h;
        for v in [f64::NAN, f64::INFINITY, 1.0e100] {
            damaged[0] = v;
            assert!(matches!(
                forecast_with(&damaged, 3, 2, never),
                Err(ForecastError::InvalidObservation)
            ));
        }
    }

    #[test]
    fn refuses_bad_engine_output_instead_of_silently_skipping_a_window() {
        let h = vec![1.0; 32];
        for output in [vec![1.0], vec![1.0, f64::NAN]] {
            assert!(matches!(
                forecast_with(&h, 3, 2, |_, _, _| ((), output.clone())),
                Err(ForecastError::InvalidPrediction)
            ));
        }
        let mut calls = 0;
        let result = walk_forward_with(&h, 3, 2, 12, 2, 2, |_, _, _| {
            calls += 1;
            ((), if calls == 1 { vec![1.0, 1.0] } else { vec![] })
        });
        assert!(matches!(result, Err(ForecastError::InvalidPrediction)));
        assert_eq!(calls, 2);
    }
}
