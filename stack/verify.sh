#!/usr/bin/env bash
set -euo pipefail
export LAB_PASS=$(openssl rand -hex 16)
project="verify$(openssl rand -hex 6)"
dc() { docker compose -p "$project" -f stack/compose.yml "$@"; }
cleanup() {
  if [ "$?" != 0 ]; then dc logs --tail 40 api worker kafka; fi
  dc down -v
}
trap cleanup EXIT
dc build api
if ! dc pull minio; then
  docker build -f stack/Minio.Dockerfile -t quay.io/minio/minio:RELEASE.2025-04-22T22-12-26Z stack
fi
dc up -d
url=http://127.0.0.1:18080
curl -fsS --retry 12 --retry-all-errors --retry-delay 3 "$url/summary"
python -m stack.bench
dc restart api
curl -fsS --retry 12 --retry-all-errors --retry-delay 3 "$url/summary" | grep '"settled":300'
curl -fsS --retry 6 --retry-all-errors --retry-delay 4 -X POST "$url/sync" > /tmp/bridge-sync-$project
curl -fsS "$url/cache" | diff - /tmp/bridge-sync-$project
curl -fsS -X POST "$url/export" | grep '"rows":300'
for i in {1..40}; do
  count=$(dc exec -T postgres psql -U postgres -Atc 'select count(*) from audit' || true)
  if [ "$count" = 300 ]; then break; fi
  sleep 2
done
echo "Kafka audit count $count"
test "$count" = 300
curl -fsS http://127.0.0.1:19090/api/v1/query?query=bridge_reconciled | grep '"1"'
curl -fsS -u "admin:$LAB_PASS" http://127.0.0.1:13000/api/dashboards/uid/ledgerbridge | python -c 'import sys,json; assert len(json.load(sys.stdin)["dashboard"]["panels"])==6'
body='{"question":"reconciliation: how many payments settled?"}'
curl -fsS -H 'Content-Type: application/json' -d "$body" "$url/context" | grep 'reconciliation'
dc exec -T ollama ollama pull qwen2.5:0.5b >/dev/null 2>&1 || dc exec -T ollama ollama pull qwen2.5:0.5b
curl -fsS -H 'Content-Type: application/json' -d "$body" "$url/analyze" | python -c 'import sys,json; r=json.load(sys.stdin); print(r); assert r["generated_tokens"]>0 and r["summary"]["settled"]==300'
