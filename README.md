# cast

The castfold forecasting engine and Rust ports of permissively licensed time-series models, moved out of
`webfold-ai/modelfold` (`src/cast`).

- **castfold.** Discretize-and-generate forecasting as one fold: a Lloyd-codebook tokenizer (`quantize`),
  a slot-factorized count fold read by Kneser-Ney (`model`, `direct`, `knfold`), closed-form linear heads
  (`linear`, `ltsf`), regime and seasonal anchors, and the GIFT-Eval / LTSF harnesses.
- **Ports (inference only, no weights).** `timesfm` (TimesFM-2.5, Apache-2.0), `chronos2` (Chronos-2,
  Apache-2.0), `toto` (Toto, Apache-2.0), `kronos` (Kronos, MIT), `gluonts` (evaluation helpers, Apache-2.0).
  Upstream licence texts and notices are in `licenses/`.
- **`cast-cli-macro`.** The `#[cli::main]` argument-parsing proc-macro the `src/bin` programs use.
- TiRex is not here: it lives in `webfold-ai/cast-tirex` under the NXAI Community Licence.

## Status

Moved by copy, with imports rewritten (`crate::cast::` to `crate::`, modelfold internals through the `modelfold`
dependency, `crate::boost` to the `boost` crate, `runtime::stats::Moments` copied to `src/stats.rs`). It has not
been built or tested in this repository yet. The first gate is, on the build box and one package at a time:
`cargo check --lib -p cast`, then `cargo test --lib -p cast`, then `cargo check --bins -p cast`, judged against the
same tests in modelfold before the move. Dependencies are pinned git revs and must be readable by you.
