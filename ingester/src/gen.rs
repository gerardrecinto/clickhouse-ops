/// xorshift64*: no dependency, deterministic per seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
}

const TENANTS: [&str; 50] = [
    "t01","t02","t03","t04","t05","t06","t07","t08","t09","t10",
    "t11","t12","t13","t14","t15","t16","t17","t18","t19","t20",
    "t21","t22","t23","t24","t25","t26","t27","t28","t29","t30",
    "t31","t32","t33","t34","t35","t36","t37","t38","t39","t40",
    "t41","t42","t43","t44","t45","t46","t47","t48","t49","t50",
];
const ROUTES: [&str; 6] = ["/v1/query", "/v1/send", "/v1/balance", "/v1/webhook", "/v1/keys", "/health"];

/// One JSONEachRow line. Tenants are skewed: low ids get far more traffic.
pub fn row(rng: &mut Rng, ts_ms: u64) -> String {
    let a = (rng.next() % 50) as usize;
    let b = (rng.next() % 50) as usize;
    let tenant = TENANTS[a.min(b)];
    let route = ROUTES[(rng.next() % 6) as usize];
    let r = rng.next() % 1000;
    let status = if r < 3 { 503 } else if r < 20 { 429 } else if r < 40 { 404 } else { 200 };
    let latency_us = 800 + (rng.next() % 4000) as u32 + if rng.next() % 100 == 0 { 200_000 } else { 0 };
    let bytes = 200 + (rng.next() % 9000) as u32;
    let (x, y) = (rng.next(), rng.next());
    format!(
        "{{\"ts\":\"{}.{:03}\",\"tenant\":\"{}\",\"route\":\"{}\",\"status\":{},\"latency_us\":{},\"bytes\":{},\"trace_id\":\"{:08x}-{:04x}-{:04x}-{:04x}-{:012x}\"}}\n",
        fmt_secs(ts_ms / 1000), ts_ms % 1000, tenant, route, status, latency_us, bytes,
        (x >> 32) as u32, (x >> 16) as u16, x as u16, (y >> 48) as u16, y & 0xFFFF_FFFF_FFFF
    )
}

/// Unix seconds to "YYYY-MM-DD HH:MM:SS" (UTC), days-from-civil inverse.
pub fn fmt_secs(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_formats() {
        assert_eq!(fmt_secs(0), "1970-01-01 00:00:00");
        assert_eq!(fmt_secs(1_000_000_000), "2001-09-09 01:46:40");
        assert_eq!(fmt_secs(1_709_164_800), "2024-02-29 00:00:00");
    }

    #[test]
    fn same_seed_same_rows() {
        let (mut a, mut b) = (Rng::new(7), Rng::new(7));
        assert_eq!(row(&mut a, 1_700_000_000_123), row(&mut b, 1_700_000_000_123));
    }

    #[test]
    fn row_is_one_json_line() {
        let r = row(&mut Rng::new(1), 1_700_000_000_000);
        assert!(r.ends_with("}\n") && r.matches('\n').count() == 1);
        assert!(r.contains("\"trace_id\":\""));
    }
}
