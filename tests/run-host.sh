#!/usr/bin/env bash
# 仅在 GitHub Actions 的临时 Linux 机器上启动隔离的官方宿主。
set -euo pipefail

[[ "${GITHUB_ACTIONS:-}" == true && "${RUNNER_OS:-}" == Linux ]]
root="$(pwd)"
work="$(mktemp -d)"
postgres_id=''
redis_id=''
mock_pid=''
host_pid=''

cleanup() {
  if [[ -n "$host_pid" ]]; then kill "$host_pid" || true; fi
  if [[ -n "$mock_pid" ]]; then kill "$mock_pid" || true; fi
  if [[ -n "$host_pid" ]]; then wait "$host_pid" || true; fi
  if [[ -n "$mock_pid" ]]; then wait "$mock_pid" || true; fi
  if [[ -n "$redis_id" ]]; then docker rm --force "$redis_id" >/dev/null; fi
  if [[ -n "$postgres_id" ]]; then docker rm --force "$postgres_id" >/dev/null; fi
  # 发行包的 plugins/official 是 0555，普通用户无法直接删除它的内容。
  # 宿主退出后只恢复本次 mktemp 目录的所有者权限。
  chmod -R u+rwX "$work"
  rm -rf -- "$work"
}
trap cleanup EXIT
trap 'echo "::error::测试宿主启动或验收失败，脚本第 $LINENO 行"' ERR

IQ_TEST_ADMIN="Aa9-$(openssl rand -hex 16)"
POSTGRES_PASSWORD="$(openssl rand -hex 20)"
export IQ_TEST_ADMIN POSTGRES_PASSWORD
redis_password="$(openssl rand -hex 20)"
echo "::add-mask::$IQ_TEST_ADMIN"
echo "::add-mask::$POSTGRES_PASSWORD"
echo "::add-mask::$redis_password"

file=codex-proxy-rs_3.70.0_linux_amd64.tar.gz
curl --fail --location --retry 3 --max-time 120 \
  "https://github.com/zyycn/codex-proxy-rs/releases/download/v3.70.0/$file" -o "$work/$file"
echo "16da651e13a28887de851351b7b4166ea073963da00a9097a2d432e39ba70171  $work/$file" | sha256sum -c -
tar -xzf "$work/$file" -C "$work"

postgres_id="$(docker run --detach --publish 127.0.0.1:25482:5432 \
  --env POSTGRES_PASSWORD --env POSTGRES_USER=codex_proxy --env POSTGRES_DB=codex_proxy postgres:17-alpine)"
redis_id="$(docker run --detach --publish 127.0.0.1:26382:6379 \
  redis:7-alpine redis-server --requirepass "$redis_password")"

for _ in {1..60}; do
  if docker exec "$postgres_id" pg_isready -h 127.0.0.1 -U codex_proxy >/dev/null; then break; fi
  sleep 1
done
docker exec "$postgres_id" pg_isready -h 127.0.0.1 -U codex_proxy

cd "$work/codex-proxy-rs"
sed -e 's/port: 8080/port: 28382/' \
  -e 's/127.0.0.1:5432/127.0.0.1:25482/' \
  -e 's/127.0.0.1:6379/127.0.0.1:26382/' \
  -e "s/postgres_password ''/postgres_password '$POSTGRES_PASSWORD'/" \
  -e "s/redis_password ''/redis_password '$redis_password'/" \
  -e "s/default_password: ''/default_password: '$IQ_TEST_ADMIN'/" \
  -e "s@../frontend/dist@../web/dist@" \
  deploy/config.example.yaml >deploy/config.yaml
env -u IQ_TEST_ADMIN -u POSTGRES_PASSWORD ./codex-proxy-rs >"$work/host.log" 2>&1 &
host_pid=$!
cd "$root"
node tests/mock-upstream.mjs &
mock_pid=$!

for _ in {1..90}; do
  if curl --fail --silent http://127.0.0.1:28382/readyz >/dev/null; then break; fi
  if ! kill -0 "$host_pid" 2>/dev/null; then
    tail -n 12 "$work/host.log"
    exit 1
  fi
  sleep 1
done
curl --fail --silent --show-error http://127.0.0.1:28382/readyz >/dev/null

source_kind="${1:-upload}"
node tests/integration.mjs dist/*-x86_64-unknown-linux-gnu.tar.gz "$source_kind"
if [[ "$source_kind" == upload ]]; then
  node tests/sync-browser.mjs
  node tests/browser.mjs
  node tests/patrol-browser.mjs
  node tests/catalog-browser.mjs
fi
