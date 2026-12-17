#!/bin/sh
# Stop briefly to copy the database and its complete WAL as one set.
set -eu
umask 077
dest=${1:?Usage: ./backup.sh NEW_DIRECTORY}
mkdir "$dest"
docker compose stop broker
trap 'docker compose start broker' EXIT
docker compose cp broker:/data/. "$dest/"
python3 - "$dest" <<'PY'
import sqlite3,sys,pathlib
directory=pathlib.Path(sys.argv[1])
source=directory/'broker.db'
if not source.is_file(): raise SystemExit('Missing database')
with sqlite3.connect(source) as db, sqlite3.connect(directory/'snapshot.sqlite') as out:
    db.backup(out)
    if out.execute('PRAGMA integrity_check').fetchone()!=('ok',):
        raise SystemExit('Invalid snapshot')
print(directory/'snapshot.sqlite')
PY
