#!/bin/sh
# T23 card, step 5: sample the network peers of knoblerd and ollama once a second (the T66 method:
# lsof on those processes), until Ctrl-C. Then prints every peer seen and the non-loopback ones.
# Usage: sh evidence/T23/connection_sample.sh [OUT_FILE]
out=${1:-$HOME/knobler-t23-connections.txt}
: > "$out"
summary() {
  echo
  echo "peers seen:"; sort -u "$out" | sed 's/^/  /'
  nonloop=$(sort -u "$out" | grep -vE '^(127\.0\.0\.1|\[::1\]|localhost)(:|$)')
  if [ -z "$nonloop" ]; then echo "outbound (non-loopback) connections: []"; else echo "outbound (non-loopback) connections:"; echo "$nonloop" | sed 's/^/  /'; fi
  echo "raw samples: $out"
  exit 0
}
trap summary INT TERM
echo "sampling knoblerd and ollama peers every second; press Ctrl-C when the run is done"
while :; do
  pids=$(pgrep -d, -f 'bin/knoblerd|ollama')
  [ -n "$pids" ] && lsof -nP -a -i -p "$pids" 2>/dev/null | awk '{for(i=1;i<=NF;i++) if (index($i,"->")) {split($i,a,"->"); print a[2]}}' >> "$out"
  sleep 1
done
