"""Runs deploy/azure.sh against stand-ins for `az` and `curl`. Nothing is created."""

import json
import os
import re
import shutil
import sqlite3
import subprocess
from pathlib import Path

import pytest

BACKEND = Path(__file__).parent.parent
BASH = shutil.which("bash")
if os.name == "nt":  # the first one in the path can belong to WSL
    BASH = next(filter(os.path.exists, [r"C:\Program Files\Git\bin\bash.exe"]), None)

AZ = """#!/usr/bin/env bash
echo "$*" >> "$LOG"
# Without it, Git Bash gives a Windows program C:/Program Files/Git/subscriptions.
[[ $1 == account || $1 == rest || ${MSYS_NO_PATHCONV:-} ]] || exit 9
case "$*" in
"account show"*) echo my-subscription ;;
"rest "*) printf '%s\\n' $OFFER ;;
"containerapp env create --help"*) echo "${HELP---environment-mode}" ;;
"containerapp env create"*) exit ${BROKEN:-0} ;;
"role assignment"*) exit ${NO_ROLE:-0} ;;
"identity create"*) printf '%s\\n' my-identity my-client my-principal ;;
"containerapp create"*) echo bmo-x.example.azurecontainerapps.io ;;
esac
"""

CURL = """#!/usr/bin/env bash
case "$*" in
*-K*) { echo "curl $*"; cat; } >> "$LOG" ;;
*) touch "$3" ;;
esac
"""


def run(
    tmp_path, offer="AzureForStudents_2018-01-01 On", image="ghcr.io/x/bmo@sha256:1", **more
):
    (tmp_path / "deploy").mkdir(exist_ok=True)
    (tmp_path / "bin").mkdir(exist_ok=True)
    shutil.copy(BACKEND / "deploy" / "azure.sh", tmp_path / "deploy")
    shutil.copy(BACKEND / "deploy" / "tables.sql", tmp_path / "deploy")
    fakes = {"az": AZ, "curl": CURL, "sha256sum": "#!/bin/sh\n"}
    for name, text in fakes.items():
        path = tmp_path / "bin" / name
        path.write_text(text, newline="\n")
        path.chmod(0o755)
    env = {
        **os.environ,
        "LOG": (tmp_path / "log").as_posix(),
        "OFFER": offer,
        "BMO_IMAGE": image,
        "CLOUDFLARE_ACCOUNT_ID": "a" * 32,
        "BMO_D1": "d" * 36,
        **more,
    }
    script = 'export PATH="$(cd bin && pwd):$PATH"; exec bash deploy/azure.sh'
    done = subprocess.run(
        [BASH, "-c", script], cwd=tmp_path, env=env, input=b"my-token\n", capture_output=True
    )
    log = tmp_path / "log"
    return done, log.read_text() if log.exists() else ""


@pytest.mark.skipif(not BASH, reason="needs bash")
def test_the_deployment_can_cost_nothing_and_writes_the_settings(tmp_path):
    done, log = run(tmp_path)
    assert done.returncode == 0, done.stderr
    assert "--min-replicas 0 --max-replicas 1" in log and "--logs-destination none" in log
    app = log.split("containerapp create --name ")[1].split()[0]
    assert f"BMO_APP_ID=/subscriptions/my-subscription/resourceGroups/{app}/providers/Microsoft.App/containerApps/{app}" in log
    assert "BMO_MONTHLY_VCPU_SECONDS=140000" in log
    assert "AZURE_CLIENT_ID=my-client" in log and "--user-assigned my-identity" in log
    # The right to stop comes before the app, and everything uses the checked subscription.
    assert log.index("role assignment create") < log.index("containerapp create")
    lines = [line for line in log.splitlines() if line.startswith(("containerapp", "group"))]
    assert lines and all("--subscription my-subscription" in line for line in lines)
    body = json.loads(re.search(r"--json (.*)", log).group(1))
    sqlite3.connect(":memory:").executescript(body["sql"])
    assert "my-token" not in next(line for line in log.splitlines() if "--json" in line)
    settings = (tmp_path / ".local" / "cloud.env").read_text()
    assert "BMO_SERVER_NAME=bmo-x.example.azurecontainerapps.io\n" in settings
    secret = settings.split("BMO_DEVICE_SECRET=")[1].split()[0]
    assert len(secret) == 48 and f"secret={secret}" in log
    output = (done.stdout + done.stderr).decode()
    assert secret not in output and "my-token" not in output
    # A second run would make the first server useless.
    assert run(tmp_path)[0].returncode != 0


@pytest.mark.skipif(not BASH, reason="needs bash")
@pytest.mark.parametrize("offer", ["PayAsYouGo_2014-09-01 Off", "AzureForStudents_2018-01-01 Off"])
def test_a_subscription_that_can_cost_money_is_refused(tmp_path, offer):
    done, log = run(tmp_path, offer)
    assert done.returncode != 0 and "create" not in log
    assert "create" not in run(tmp_path, image="ghcr.io/x/bmo:latest")[1]


@pytest.mark.skipif(not BASH, reason="needs bash")
def test_a_failure_leaves_nothing_behind(tmp_path):
    for limit in ("0", "140001", "many"):
        done, log = run(tmp_path, BMO_MONTHLY_VCPU_SECONDS=limit)
        assert done.returncode != 0 and not log
    done, log = run(tmp_path, HELP="")
    assert done.returncode != 0 and "group create" not in log
    (tmp_path / "log").unlink()
    done, log = run(tmp_path, BROKEN="1")
    assert done.returncode != 0 and re.search(r"group delete --name bmo-\w{16} --yes", log)
    assert not (tmp_path / ".local" / "cloud.env").exists()
    (tmp_path / "log").unlink()
    done, log = run(tmp_path, NO_ROLE="1", PAUSE="0")
    assert done.returncode != 0 and log.count("role assignment create") == 6
    assert "group delete" in log and "containerapp create" not in log
    # Azure only finds the role while its group exists.
    last = [log.rindex(f"{what} delete") for what in ("assignment", "definition", "group")]
    assert last == sorted(last)
