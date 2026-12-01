mod gen;
mod metrics;

use metrics::Metrics;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

static M: Metrics = Metrics::new();

fn env(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

async fn serve_metrics(addr: String) {
    let l = TcpListener::bind(&addr).await.expect("bind metrics");
    loop {
        let Ok((mut s, _)) = l.accept().await else { continue };
        tokio::spawn(async move {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            let body = M.render();
            let resp = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/plain; version=0.0.4\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(), body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        });
    }
}

async fn worker(id: u64, url: Arc<String>, batch: usize, deadline: Option<Instant>) {
    let client = reqwest::Client::builder().pool_max_idle_per_host(2).build().unwrap();
    let query = "INSERT INTO api_events FORMAT JSONEachRow";
    let mut rng = gen::Rng::new(0x9E37_79B9 ^ (id + 1) * 7919 ^ now_ms());
    while deadline.map_or(true, |d| Instant::now() < d) {
        let ts = now_ms();
        let mut body = String::with_capacity(batch * 190);
        for i in 0..batch {
            body += &gen::row(&mut rng, ts - (i as u64 % 1000));
        }
        let mut delay = 0.2;
        loop {
            let t = Instant::now();
            let res = client.post(format!("{}/?query={}", url, query.replace(' ', "%20"))).body(body.clone()).send().await;
            match res {
                Ok(r) if r.status().is_success() => {
                    M.observe(t.elapsed().as_secs_f64());
                    M.rows.fetch_add(batch as u64, Relaxed);
                    M.batches.fetch_add(1, Relaxed);
                    break;
                }
                other => {
                    M.errors.fetch_add(1, Relaxed);
                    match other {
                        Ok(r) => eprintln!("insert failed: HTTP {}", r.status()),
                        Err(e) => eprintln!("insert failed: {e}"),
                    }
                    tokio::time::sleep(Duration::from_secs_f64(delay)).await;
                    delay = (delay * 2.0).min(5.0);
                }
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let url = Arc::new(env("CH_URL", "http://localhost:8123"));
    let workers: u64 = env("WORKERS", "4").parse().expect("WORKERS");
    let batch: usize = env("BATCH", "20000").parse().expect("BATCH");
    let secs: u64 = env("DURATION_SECS", "0").parse().expect("DURATION_SECS");
    let deadline = (secs > 0).then(|| Instant::now() + Duration::from_secs(secs));
    tokio::spawn(serve_metrics(env("METRICS_ADDR", "0.0.0.0:9100")));

    let start = Instant::now();
    let handles: Vec<_> = (0..workers).map(|i| tokio::spawn(worker(i, url.clone(), batch, deadline))).collect();
    if deadline.is_some() {
        for h in handles {
            let _ = h.await;
        }
        let rows = M.rows.load(Relaxed);
        println!("rows={} batches={} errors={} secs={:.1} rows_per_sec={:.0}",
            rows, M.batches.load(Relaxed), M.errors.load(Relaxed), start.elapsed().as_secs_f64(),
            rows as f64 / start.elapsed().as_secs_f64());
    } else {
        tokio::signal::ctrl_c().await.ok();
    }
}
