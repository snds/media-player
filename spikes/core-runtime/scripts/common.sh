# Shared settings. Tools come from the CORE-002 spike; nothing is downloaded twice.
SPIKE=$(cd "$(dirname "$0")/.." && pwd)
TOOLS=$SPIKE/../core-bindings/build/tools
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
SERVER_PORT=8810
start_server() { # optional static dir
  lsof -nP -iTCP:$SERVER_PORT -sTCP:LISTEN >/dev/null 2>&1 && return 0
  (cd "$SPIKE" && cargo build --release --bin fake-server -q)
  nohup "$SPIKE/target/release/fake-server" $SERVER_PORT "$SPIKE/web/dist" > "$SPIKE/build/fake-server.log" 2>&1 &
  disown
  sleep 1
}
