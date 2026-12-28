//! Rolling chart histories and open-scale ceilings.

use std::collections::VecDeque;

/// The last `len` values of a chart.
#[derive(Clone, Debug)]
pub struct Ring {
    values: VecDeque<f32>,
    len: usize,
}

impl Ring {
    pub fn new(len: usize) -> Self {
        Self { values: VecDeque::with_capacity(len), len }
    }

    pub fn push(&mut self, v: f32) {
        if self.len == 0 {
            return;
        }
        if self.values.len() == self.len {
            self.values.pop_front();
        }
        // Non-finite samples would poison max() and chart scaling.
        self.values.push_back(if v.is_finite() { v } else { 0.0 });
    }

    pub fn last(&self) -> f32 {
        self.values.back().copied().unwrap_or(0.0)
    }

    pub fn max(&self) -> f32 {
        self.values.iter().copied().fold(0.0_f32, f32::max)
    }

    pub fn scaled(&self, top: f32) -> Vec<f32> {
        let mut out = vec![0.0; self.len];
        if !top.is_finite() || top <= 0.0 {
            return out;
        }
        let offset = self.len - self.values.len();
        for (slot, &v) in out[offset..].iter_mut().zip(&self.values) {
            *slot = (v / top).clamp(0.0, 1.0);
        }
        out
    }
}

/// Calm top for an open-scale chart: smallest of 1, 2, 5 times a power of ten >= `max`, never below `least`.
pub fn ceiling(max: f32, least: f32) -> f32 {
    let floor = if least.is_finite() && least > 0.0 { least } else { 0.0 };
    let target = if max.is_finite() { max.max(floor) } else { floor };
    if target <= 0.0 {
        return 0.0;
    }
    // Use f64 so powers of ten near f32 precision boundaries do not overshoot.
    let exp = (target as f64).log10().floor() as i32;
    let base = 10.0_f64.powi(exp);
    for step in [1.0, 2.0, 5.0] {
        let top = (step * base) as f32;
        if top >= target {
            return if top.is_finite() { top } else { target };
        }
    }
    let top = 10.0_f64.powi(exp + 1) as f32;
    if top.is_finite() {
        top
    } else {
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() <= b.abs() * 1e-6, "got {a}, expected {b}");
    }

    fn approx_slice(got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len());
        for (&a, &b) in got.iter().zip(want) {
            approx(a, b);
        }
    }

    #[test]
    fn empty_and_zero_len() {
        let r = Ring::new(4);
        approx(r.last(), 0.0);
        approx(r.max(), 0.0);
        approx_slice(&r.scaled(10.0), &[0.0, 0.0, 0.0, 0.0]);

        let mut z = Ring::new(0);
        z.push(5.0);
        approx(z.last(), 0.0);
        approx(z.max(), 0.0);
        assert!(z.scaled(10.0).is_empty());
    }

    #[test]
    fn order_padding_and_eviction() {
        let mut r = Ring::new(3);
        r.push(10.0);
        r.push(30.0);
        approx(r.last(), 30.0);
        approx(r.max(), 30.0);
        approx_slice(&r.scaled(40.0), &[0.0, 0.25, 0.75]);

        r.push(20.0);
        approx_slice(&r.scaled(40.0), &[0.25, 0.75, 0.5]);

        r.push(5.0);
        approx(r.last(), 5.0);
        approx(r.max(), 30.0);
        approx_slice(&r.scaled(40.0), &[0.75, 0.5, 0.125]);

        r.push(4.0);
        approx(r.last(), 4.0);
        approx(r.max(), 20.0);
    }

    #[test]
    fn non_finite_and_clamping() {
        let mut r = Ring::new(5);
        r.push(f32::NAN);
        r.push(f32::INFINITY);
        r.push(f32::NEG_INFINITY);
        r.push(-5.0);
        r.push(25.0);
        approx(r.last(), 25.0);
        approx(r.max(), 25.0);
        approx_slice(&r.scaled(10.0), &[0.0, 0.0, 0.0, 0.0, 1.0]);
        approx_slice(&r.scaled(0.0), &[0.0, 0.0, 0.0, 0.0, 0.0]);
        approx_slice(&r.scaled(-10.0), &[0.0, 0.0, 0.0, 0.0, 0.0]);
        approx_slice(&r.scaled(f32::NAN), &[0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn ceiling_steps_and_floor() {
        approx(ceiling(0.0, 100.0), 100.0);
        approx(ceiling(50.0, 100.0), 100.0);
        approx(ceiling(100.0, 100.0), 100.0);
        approx(ceiling(100.1, 100.0), 200.0);
        approx(ceiling(200.0, 100.0), 200.0);
        approx(ceiling(200.1, 100.0), 500.0);
        approx(ceiling(500.0, 100.0), 500.0);
        approx(ceiling(500.1, 100.0), 1000.0);
        approx(ceiling(0.05, 0.0), 0.05);
        approx(ceiling(0.051, 0.0), 0.1);
        approx(ceiling(1_500_000.0, 100_000.0), 2_000_000.0);
        approx(ceiling(f32::NAN, 10.0), 10.0);
        approx(ceiling(0.0, 0.0), 0.0);
    }
}
