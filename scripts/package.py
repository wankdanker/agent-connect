"""Package a target's release executable and operator documentation."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from string import Template
import tarfile
import zipfile

target = sys.argv[1]
arch = {"x86_64": "amd64", "aarch64": "arm64"}[target.split("-")[0]]
system = "windows" if "windows" in target else "macos" if "apple" in target else "linux"
version = next(line.split('"')[1] for line in Path("Cargo.toml").read_text().splitlines()
               if line.startswith("version") and "=" in line)  # [workspace.package]
exe = "agent-connect.exe" if system == "windows" else "agent-connect"
binary = Path(os.getenv("CARGO_TARGET_DIR", "target")) / target / "release" / exe
out = Path("dist")
out.mkdir(exist_ok=True)
name = f"agent-connect-{version}-{system}-{arch}"
files = [(binary, exe), ("README.md", "README.md"), ("docs/AGENT.md", "docs/AGENT.md"), ("docs/COOLIFY.md", "docs/COOLIFY.md"), ("docs/OAUTH.md", "docs/OAUTH.md"), ("docs/INSTALL.md", "docs/INSTALL.md"), ("docs/ACCOUNTS.md", "docs/ACCOUNTS.md"),
         ("deploy/packaging/licenses/clyops-LICENSE", "Clyops-LICENSE"), ("scripts/init.sh", "init.sh")]
if system == "windows":
    with zipfile.ZipFile(out / (name + ".zip"), "w", zipfile.ZIP_DEFLATED) as z:
        for src, dest in files:
            z.write(src, name + "/" + dest)
else:
    with tarfile.open(out / (name + ".tar.gz"), "w:gz") as tar:
        for src, dest in files:
            tar.add(src, name + "/" + dest)
if system == "linux":
    config = Template(Path("deploy/packaging/nfpm.yaml").read_text()).substitute(
        ARCH=arch, VERSION=version, BINARY=str(binary))
    with tempfile.NamedTemporaryFile(mode="w", suffix=".yaml") as f:
        f.write(config)
        f.flush()
        for kind in ("deb", "rpm"):
            subprocess.run(["nfpm", "package", "--config", f.name,
                            "--packager", kind, "--target", str(out / (name + "." + kind))],
                           check=True)
with (out / (name + ".sha256")).open("w") as sums:
    for item in sorted(out.glob(name + ".*")):
        if item.suffix != ".sha256":
            print(hashlib.sha256(item.read_bytes()).hexdigest(), " " + item.name, file=sums)
