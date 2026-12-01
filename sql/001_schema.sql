-- Raw API gateway events. Sorted by (tenant, route, minute) so a per-tenant
-- query reads a few granules instead of the whole table.
CREATE TABLE IF NOT EXISTS api_events
(
    ts         DateTime64(3)           CODEC(Delta, ZSTD),
    tenant     LowCardinality(String),
    route      LowCardinality(String),
    status     UInt16,
    latency_us UInt32                  CODEC(T64, ZSTD),
    bytes      UInt32                  CODEC(T64, ZSTD),
    trace_id   UUID
)
ENGINE = MergeTree
PARTITION BY toDate(ts)
ORDER BY (tenant, route, toStartOfMinute(ts))
TTL toDateTime(ts) + INTERVAL 30 DAY;

-- Same data, time-first sort order. Used only to measure what the sort key buys.
CREATE TABLE IF NOT EXISTS api_events_by_time AS api_events
ENGINE = MergeTree
PARTITION BY toDate(ts)
ORDER BY (ts);

-- One-minute rollup, filled on insert by the materialized view below.
CREATE TABLE IF NOT EXISTS api_1m
(
    minute   DateTime,
    tenant   LowCardinality(String),
    route    LowCardinality(String),
    reqs     AggregateFunction(count),
    errors   AggregateFunction(countIf, UInt8),
    lat_q    AggregateFunction(quantiles(0.5, 0.99), UInt32)
)
ENGINE = AggregatingMergeTree
PARTITION BY toDate(minute)
ORDER BY (tenant, route, minute)
TTL minute + INTERVAL 400 DAY;

CREATE MATERIALIZED VIEW IF NOT EXISTS api_1m_mv TO api_1m AS
SELECT
    toStartOfMinute(ts)                  AS minute,
    tenant,
    route,
    countState()                         AS reqs,
    countIfState(status >= 500)          AS errors,
    quantilesState(0.5, 0.99)(latency_us) AS lat_q
FROM api_events
GROUP BY minute, tenant, route;
