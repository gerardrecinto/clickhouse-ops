# clickhouse-ops

**Live results:** https://gerardrecinto.github.io/clickhouse-ops/ · [![ci](https://github.com/gerardrecinto/clickhouse-ops/actions/workflows/ci.yml/badge.svg)](https://github.com/gerardrecinto/clickhouse-ops/actions/workflows/ci.yml)

A Rust ingester pushes about 1 million API events per second into a real ClickHouse, with Prometheus and Grafana watching both. It shows the three decisions that decide whether ClickHouse stays fast: the sort key, batch size, and rollups.

## Run it

Needs Docker and a Rust toolchain for the unit tests only.

```bash
git clone https://github.com/gerardrecinto/clickhouse-ops && cd clickhouse-ops
make up        # ClickHouse 25.8, Prometheus, Grafana
make load      # 60 seconds of synthetic traffic from the Rust ingester
make bench     # same question against three table layouts
```

Grafana: http://localhost:3000 (dashboard "ClickHouse ingest"). Prometheus: http://localhost:9090. `make test` runs the Rust unit tests and the end-to-end check. `make down` removes everything.

## What is in it

| Piece | What it does |
|---|---|
| `sql/001_schema.sql` | MergeTree table sorted by `(tenant, route, minute)`, daily partitions, 30 day TTL, `LowCardinality`, Delta and T64 codecs |
| `api_1m` + materialized view | One-minute rollup in an AggregatingMergeTree: request count, 5xx count, p50 and p99 states |
| `ingester/` | Rust, tokio, batched `JSONEachRow` over HTTP, retry with backoff, Prometheus `/metrics` with an insert latency histogram. Four unit tests |
| `prometheus/` | Scrapes ClickHouse's built-in endpoint and the ingester. Alerts on insert errors and part count |
| `grafana/` | Provisioned dashboard: rows per second, insert p50 and p99, active parts, queries per second |
| `tests/run.sh` | Loads data, checks Prometheus sees the ingester, rollup equals raw, sort key prunes, TTL exists. Runs in CI |

## Measured results

From one run on a 4 CPU Docker Desktop VM on a laptop, 30 seconds, 4 workers, 20,000 rows per batch, zero errors:

| | |
|---|---|
| Ingest | 31.44M rows, about 1.05M rows per second |
| Disk | 31.44M rows in 654 MiB (1.05 GiB uncompressed) |
| Query: p99 latency for one tenant and route, last hour | |
| sorted by `(tenant, route, minute)` | read 166,496 rows |
| sorted by `(ts)` | read 31,440,000 rows |
| `api_1m` rollup | read 2,394 rows (the whole rollup, one granule) |

The rows-read numbers are the point. Millisecond timings on a table this small are noise, so they are not claimed. The time-first table reads everything because all the data is inside the last hour; with a long history and a short window it would prune by time and the gap would shrink. `make bench` reproduces the comparison.

## Decisions and trade-offs

- **Sort key `(tenant, route, minute)`, not `(ts)`.** Dashboards and customer queries filter by tenant first. The cost is that a pure time-range scan across all tenants no longer prunes. Flip it if most queries are fleet-wide time ranges.
- **Large batches.** Each insert creates a part. 20,000-row batches keep active parts low enough to merge; small batches show up as a rising `MaxPartCountForPartition`, which is why that metric has an alert. The cost is latency: a row waits for its batch to fill.
- **Rollup on insert (materialized view) vs at query time.** Dashboards read a few thousand rows instead of millions. The cost is write amplification and extra disk (30 MiB here for the quantile states), and the rollup is fixed to the columns chosen up front.
- **Skewed synthetic tenants.** Low tenant ids get far more traffic, so the benchmark is not a best case.

## What this does not claim

Single node, no replication, no Keeper, no sharding, synthetic data, no TLS or auth on the local stack. The throughput number is one laptop run, not a benchmark. The rollup was checked for count equality, not for quantile accuracy.

## A bug I hit

The first load run had no end time in compose, so it ran until the Docker VM disk filled at 119.7M rows. Prometheus then failed with `no space left on device` on its WAL and exited, so the dashboard went blank while ClickHouse kept answering. The ingester now stops after 60 seconds by default, and `DURATION_SECS=0` runs it until stopped.

## Layout

```
sql/          schema, rollup and view
ingester/     Rust ingester and Dockerfile
prometheus/   scrape config and alert rules
grafana/      provisioned datasource and dashboard
scripts/      bench.sh
tests/        run.sh
```
