#!/usr/bin/env bash
# End-to-end check against real ClickHouse, Prometheus and the Rust ingester.
set -euo pipefail
cd "$(dirname "$0")/.."
ch() { docker compose exec -T clickhouse clickhouse-client "$@"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

docker compose up -d --wait clickhouse prometheus >/dev/null
ch -q "TRUNCATE TABLE api_events; TRUNCATE TABLE api_1m; TRUNCATE TABLE api_events_by_time"

# 1. load for 20s and scrape the ingester while it runs
DURATION_SECS=20 docker compose --profile load up -d ingester >/dev/null
sleep 12
up=$(curl -s localhost:9090/api/v1/query --data-urlencode 'query=up{job="ingester"}' | grep -o '"value":\[[^]]*"1"\]' || true)
[ -n "$up" ] || fail "Prometheus does not see the ingester as up"
docker compose wait ingester >/dev/null 2>&1 || sleep 12
rows=$(ch -q "SELECT count() FROM api_events")
[ "$rows" -gt 1000000 ] || fail "expected more than 1M rows, got $rows"
echo "ok  loaded $rows rows, ingester visible in Prometheus"

# 2. rollup matches raw
raw=$(ch -q "SELECT count() FROM api_events")
agg=$(ch -q "SELECT countMerge(reqs) FROM api_1m")
[ "$raw" = "$agg" ] || fail "rollup $agg != raw $raw"
echo "ok  rollup count equals raw count ($agg)"

# 3. sort key prunes
./scripts/bench.sh >/dev/null
read -r sorted bytime < <(ch -q "SELECT
  anyIf(read_rows, log_comment='bench:sorted'), anyIf(read_rows, log_comment='bench:by_time')
  FROM (SELECT log_comment, read_rows FROM system.query_log
        WHERE type='QueryFinish' AND log_comment LIKE 'bench:%' AND event_time > now() - INTERVAL 10 MINUTE
        ORDER BY event_time DESC LIMIT 1 BY log_comment) FORMAT TSV")
[ "$sorted" -lt $((bytime / 20)) ] || fail "sort key read $sorted rows vs $bytime, expected under 5%"
echo "ok  sort key read $sorted rows, time-first layout read $bytime"

# 4. TTL is set
ch -q "SHOW CREATE TABLE api_events" | grep -q "TTL" || fail "TTL missing"
echo "ok  TTL present"
