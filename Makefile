.PHONY: up load bench test down
up:    ; docker compose up -d --wait clickhouse prometheus grafana
load:  ; docker compose --profile load run --rm -T ingester
bench: ; ./scripts/bench.sh
test:  ; cd ingester && cargo test && cd .. && ./tests/run.sh
down:  ; docker compose --profile load down -v
