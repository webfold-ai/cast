# cast

The castfold forecasting engine and Rust ports of permissively licensed time-series models, moved out of
`webfold-ai/modelfold` (`src/cast`).

- **castfold.** Discretize-and-generate forecasting as one fold: a Lloyd-codebook tokenizer (`quantize`),
  a slot-factorized count fold read by Kneser-Ney (`model`, `direct`, `knfold`), closed-form linear heads
  (`linear`, `ltsf`), regime and seasonal anchors, and the GIFT-Eval / LTSF harnesses.
- **Ports (inference only, no weights).** `timesfm` (TimesFM-2.5, Apache-2.0), `chronos2` (Chronos-2,
  Apache-2.0), `toto` (Toto, Apache-2.0), `kronos` (Kronos, MIT), `gluonts` (evaluation helpers, Apache-2.0).
  Upstream licence texts and notices are in `licenses/`.
- **`plant`.** The manufacturing applicative: plant sensor streams and manufacturing text, riding the
  same engine.
- **`cast-cli-macro`.** The `#[cli::main]` argument-parsing proc-macro the `src/bin` programs use.
- TiRex is not here: it lives in `webfold-ai/cast-tirex` under the NXAI Community Licence.

## Status

Moved by copy, with imports rewritten (`crate::cast::` to `crate::`, modelfold internals through the `modelfold`
dependency, `crate::boost` to the `boost` crate, `runtime::stats::Moments` copied to `src/stats.rs`).

Measured on the build box, one package at a time, at `d4afab3`:

| gate | result |
|---|---|
| `cargo check --lib -p cast` | exit 0 |
| `cargo check --bins -p cast` | exit 0 |
| `cargo test --lib -p cast` | 218 passed / 1 failed / 4 ignored |

The one failure is `linear::tests::merge_is_exact`, which fails on `modelfold` `main` too (it was
`cast::linear::tests::merge_is_exact` there) — the same test, the same failure, in its new home. The four
ignored tests need the real published checkpoints.

Dependencies are pinned git revs and must be readable by you. `modelfold` is pinned at `8e93576c`, the
`main` that no longer carries its own copy of the engine.

## Bounded native caller profile

`Foundation::forecast_checked(history, season, horizon)` uses the existing
engine on explicitly ordered finite observations, returning point forecasts and a
same-prefix seasonal-naive comparator in caller units. An initial checked profile
bounds history to 2,048 points, horizon to 32 steps and seasonal period to 128
samples, minimum prefix max(8, season + 2 × horizon), and absolute observation
magnitude ≤ 1e50 (raw power-sum headroom). It does not silently impute missing values.

`Foundation::held_out_backtest(history, season, horizon, first_origin, stride, windows)`
refits the engine at each requested origin using only the preceding observations,
then evaluates the same unseen target window against both the selected head and
seasonal-naive comparator. The bounded profile admits at most four non-overlapping
target windows. Earlier observations may move into later training prefixes.
The older `Foundation::backtest` reads the already-fitted history and is a
retrospective diagnostic, **not independently held-out evaluation**.

Approximate point-head uncertainty must convert the routing screen's standardized
residual MAE into caller units with the forecast normalization scale. Direct
head native quantiles retain their existing behavior. These are source-native
tools, not a hosted API, authorization, billing or production performance claim.

## Serve your own observations

The [native authenticated forecast API](service/README.md) supports caller-supplied point forecasts and retrospective rolling-origin evaluation against a seasonal-naive baseline. Independent operator credentials, no hosted-account or model-checkpoint claim.
