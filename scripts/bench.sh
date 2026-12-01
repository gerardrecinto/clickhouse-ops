#!/usr/bin/env bash
# Same question against three layouts. Prints rows read and time from system.query_log.
set -euo pipefail
cd "$(dirname "$0")/.."
ch() { docker compose exec -T clickhouse clickhouse-client "$@"; }

if [ "$(ch -q 'SELECT count() FROM api_events_by_time')" = "0" ]; then
  echo "copying api_events into api_events_by_time (time-first sort key)..."
  ch -q "INSERT INTO api_events_by_time SELECT * FROM api_events"
fi

T="tenant = 't30' AND route = '/v1/query' AND ts >= now() - INTERVAL 1 HOUR"
run() { # label sql
  ch --log_comment="bench:$1" -q "$2 FORMAT Null" >/dev/null
  ch --log_comment="bench:$1" -q "$2 FORMAT Null" >/dev/null   # second run = warm cache
}
run sorted   "SELECT quantile(0.99)(latency_us) FROM api_events WHERE $T"
run by_time  "SELECT quantile(0.99)(latency_us) FROM api_events_by_time WHERE $T"
run rollup   "SELECT quantilesMerge(0.5, 0.99)(lat_q) FROM api_1m WHERE tenant = 't30' AND route = '/v1/query' AND minute >= now() - INTERVAL 1 HOUR"

ch -q "SYSTEM FLUSH LOGS"
ch --format PrettyCompactMonoBlock -q "
SELECT replaceOne(log_comment, 'bench:', '') AS layout,
       read_rows, formatReadableSize(read_bytes) AS read_bytes, query_duration_ms AS ms
FROM system.query_log
WHERE type = 'QueryFinish' AND log_comment LIKE 'bench:%' AND event_time > now() - INTERVAL 10 MINUTE
ORDER BY event_time DESC LIMIT 1 BY log_comment"
