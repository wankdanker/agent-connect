"""Check generated credentials, permissions and refusal to overwrite either file."""
from pathlib import Path
import hashlib
import json
import subprocess
import tempfile

script = Path(__file__).resolve().parents[1] / "scripts" / "init.sh"
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    subprocess.run([script], cwd=root, check=True)
    plain = root / "accounts.json"
    hashes = root / "accounts.sha256"
    assert plain.stat().st_mode & 0o777 == 0o600
    credentials = json.loads(plain.read_text())
    digest_map = json.loads(hashes.read_text())
    seen = set()
    for user in ("alice", "bob"):
        for role in ("human", "agent"):
            token = credentials[user][role]
            assert len(bytes.fromhex(token)) == 32 and token not in seen
            seen.add(token)
            assert digest_map[user][role] == hashlib.sha256(token.encode()).hexdigest()
    assert subprocess.run([script], cwd=root).returncode != 0
    assert json.loads(plain.read_text()) == credentials
    plain.unlink()
    assert subprocess.run([script], cwd=root).returncode != 0
    assert not plain.exists() and json.loads(hashes.read_text()) == digest_map
