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

Dependencies are pinned git revs and must be readable by you. `modelfold` is pinned at `b1b8da95`, the
revision the engine reads; it should be re-pinned to post-move `main` once `modelfold` has dropped its own
copy of the engine.
