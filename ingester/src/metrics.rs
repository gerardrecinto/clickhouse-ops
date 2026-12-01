use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub const BOUNDS: [f64; 11] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0];

pub struct Metrics {
    pub rows: AtomicU64,
    pub batches: AtomicU64,
    pub errors: AtomicU64,
    buckets: [AtomicU64; 11],
    inf: AtomicU64,
    sum_micros: AtomicU64,
}

impl Metrics {
    pub const fn new() -> Self {
        const Z: AtomicU64 = AtomicU64::new(0);
        Metrics { rows: Z, batches: Z, errors: Z, buckets: [Z; 11], inf: Z, sum_micros: Z }
    }

    pub fn observe(&self, secs: f64) {
        for (i, b) in BOUNDS.iter().enumerate() {
            if secs <= *b {
                self.buckets[i].fetch_add(1, Relaxed);
            }
        }
        self.inf.fetch_add(1, Relaxed);
        self.sum_micros.fetch_add((secs * 1e6) as u64, Relaxed);
    }

    pub fn render(&self) -> String {
        let mut s = String::new();
        s += "# TYPE ingester_rows_total counter\n";
        s += &format!("ingester_rows_total {}\n", self.rows.load(Relaxed));
        s += "# TYPE ingester_batches_total counter\n";
        s += &format!("ingester_batches_total {}\n", self.batches.load(Relaxed));
        s += "# TYPE ingester_insert_errors_total counter\n";
        s += &format!("ingester_insert_errors_total {}\n", self.errors.load(Relaxed));
        s += "# TYPE ingester_insert_seconds histogram\n";
        for (i, b) in BOUNDS.iter().enumerate() {
            s += &format!("ingester_insert_seconds_bucket{{le=\"{}\"}} {}\n", b, self.buckets[i].load(Relaxed));
        }
        s += &format!("ingester_insert_seconds_bucket{{le=\"+Inf\"}} {}\n", self.inf.load(Relaxed));
        s += &format!("ingester_insert_seconds_sum {}\n", self.sum_micros.load(Relaxed) as f64 / 1e6);
        s += &format!("ingester_insert_seconds_count {}\n", self.inf.load(Relaxed));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_are_cumulative() {
        let m = Metrics::new();
        m.observe(0.004);
        m.observe(0.2);
        let out = m.render();
        assert!(out.contains("ingester_insert_seconds_bucket{le=\"0.005\"} 1"));
        assert!(out.contains("ingester_insert_seconds_bucket{le=\"0.25\"} 2"));
        assert!(out.contains("ingester_insert_seconds_bucket{le=\"+Inf\"} 2"));
        assert!(out.contains("ingester_insert_seconds_count 2"));
    }
}
