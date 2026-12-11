#!/bin/sh
# Runs under the caller's per-container flock. The SSH input pipe owns the lease.
set -eu
container=$1
scope=$(docker inspect --format '{{index .Config.Labels "scope"}}' "$container")
binding=$(docker inspect --format '{{range index .HostConfig.PortBindings "8188/tcp"}}{{println .HostIp}}{{end}}' "$container")
if [ "$scope" != "$container" ] || [ "$binding" != "127.0.0.1" ]; then
    echo INELIGIBLE
    exit 1
fi
owned=0
used=0
cleanup() {
    if [ "$owned" = 0 ]; then return; fi
    queue=$(docker exec "$container" /work/fast-comfy/bin/python -c '
import json, urllib.request
with urllib.request.urlopen("http://127.0.0.1:8188/queue", timeout=2) as response:
    queues = json.load(response)
print("busy" if queues["queue_running"] or queues["queue_pending"] else "idle")
' 2>/dev/null) || queue=unknown
    if [ "$queue" = idle ] || { [ "$queue" = unknown ] && [ "$used" = 0 ]; }; then
        docker stop --time 5 "$container" >/dev/null
        echo STOPPED
    else
        echo "RETAINED_$queue"
    fi
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
running=$(docker inspect --format '{{.State.Running}}' "$container")
if [ "$running" = false ]; then
    docker start "$container" >/dev/null
    owned=1
    docker exec -d -w /work/ComfyUI "$container" /work/fast-comfy/bin/python main.py \
        --listen 0.0.0.0 --port 8188 --disable-all-custom-nodes --disable-auto-launch
fi
address=$(docker port "$container" 8188/tcp)
case "$address" in
    127.0.0.1:*) port=${address#127.0.0.1:} ;;
    *) exit 1 ;;
esac
case "$port" in ''|*[!0-9]*) exit 1 ;; esac
echo "PORT $port $owned"
while IFS= read -r event; do
    case "$event" in
        USED) used=1 ;;
        FINISH) break ;;
    esac
done
