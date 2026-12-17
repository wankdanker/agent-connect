#!/bin/sh
set -eu
file=${1:?Usage: ./restore.sh SNAPSHOT NEW_PROJECT}
project=${2:?Choose an unused Compose project name}
python3 - "$file" <<'PY'
import pathlib, sqlite3, sys
with sqlite3.connect(pathlib.Path(sys.argv[1]).resolve().as_uri()+'?mode=ro',uri=True) as db:
    if db.execute('PRAGMA integrity_check').fetchone()!=('ok',):
        raise SystemExit('Invalid snapshot')
    db.execute('SELECT id FROM rooms LIMIT 1')
PY
docker compose -p "$project" run --rm -T --no-deps --entrypoint /bin/sh broker -c '
set -euC
umask 077
for f in /data/broker.db*; do
    if [ -e "$f" ]; then echo "Destination already has data" >&2; exit 1; fi
done
cat > /data/broker.db' < "$file"
echo "Snapshot restored. Start the broker with docker compose -p $project up -d --no-build --wait"
