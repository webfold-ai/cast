//! `cast::stats` — the `(Σ, Σ², n)` statistics monoid the accumulators in this crate compose.
//!
//! Copied verbatim from `modelfold::runtime::stats::Moments` (the `modelfold` crate keeps its own
//! copy for its own faces). It is a self-contained ~70-line struct with no dependency on any other
//! `modelfold` module, so `cast` carries its own rather than reaching sideways into a much larger
//! module for one accumulator. The behaviour is identical: `push` folds one observation in, `pop`
//! removes one exactly, `merge` combines two accumulators order-free.
//!
//! Within `cast` there is exactly one `(n, sum, sum_sq)` fold/fuse — [`crate::moments::MomentAccum`]
//! composes this one rather than keeping a second copy that happens to agree by construction.

/// The `(Σ, Σ², n)` monoid every statistic in this module is. `pop` removes a value exactly, so a
/// rolling window is push-then-pop — O(1), exactly unfoldable, never a re-scan
/// (`Collapse.streaming_exact_removal`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moments {
    pub sum: f64,
    pub sum_sq: f64,
    pub n: u64,
}

impl Moments {
    pub const fn new() -> Self {
        Self {
            sum: 0.0,
            sum_sq: 0.0,
            n: 0,
        }
    }

    /// Fold one observation in.
    pub fn push(&mut self, x: f64) {
        self.sum += x;
        self.sum_sq += x * x;
        self.n += 1;
    }

    /// Remove one observation exactly — the window removal.
    pub fn pop(&mut self, x: f64) {
        debug_assert!(self.n > 0);
        self.sum -= x;
        self.sum_sq -= x * x;
        self.n -= 1;
    }

    /// Combine two accumulators (order-free; shards in any order).
    pub fn merge(&mut self, o: &Moments) {
        self.sum += o.sum;
        self.sum_sq += o.sum_sq;
        self.n += o.n;
    }

    pub fn mean(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.sum / self.n as f64
        }
    }

    /// Sample variance (n ≥ 2, else 0).
    pub fn variance(&self) -> f64 {
        if self.n < 2 {
            return 0.0;
        }
        let m = self.mean();
        let s = self.sum_sq - 2.0 * m * self.sum + self.n as f64 * m * m;
        (s / (self.n - 1) as f64).max(0.0)
    }

    pub fn std(&self) -> f64 {
        self.variance().sqrt()
    }

    /// The z-score of `x` against this accumulator — the divide, `x = B/U`.
    pub fn z(&self, x: f64) -> f64 {
        let s = self.std();
        if s < 1e-12 {
            0.0
        } else {
            (x - self.mean()) / s
        }
    }
}
