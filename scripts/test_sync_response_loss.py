#!/usr/bin/env python3
"""Black-box test for a lost central receipt across an agent restart."""

from __future__ import annotations

import ipaddress
import json
import os
import secrets
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PROJECT = f"fieldwork-it-{os.getpid()}-{secrets.token_hex(3)}"


def free_ports(count: int) -> list[int]:
    sockets = [socket.socket() for _ in range(count)]
    try:
        for sock in sockets:
            sock.bind(("127.0.0.1", 0))
        return [int(sock.getsockname()[1]) for sock in sockets]
    finally:
        for sock in sockets:
            sock.close()


def available_test_subnet() -> str:
    networks = subprocess.check_output(
        ["docker", "network", "ls", "-q"],
        cwd=ROOT,
        text=True,
    ).split()
    used = subprocess.check_output(
        [
            "docker",
            "network",
            "inspect",
            "--format",
            "{{range .IPAM.Config}}{{println .Subnet}}{{end}}",
            *networks,
        ],
        cwd=ROOT,
        text=True,
    )
    used_subnets = [
        ipaddress.ip_network(line.strip())
        for line in used.splitlines()
        if line.strip()
    ]
    for third_octet in range(256):
        subnet = f"10.241.{third_octet}.0/24"
        candidate = ipaddress.ip_network(subnet)
        if all(not candidate.overlaps(existing) for existing in used_subnets):
            return subnet
    raise RuntimeError("No unused test subnet remains in 10.241.0.0/16")


proxy_port, agent_port = free_ports(2)
environment = os.environ.copy()
environment.update(
    {
        "FIELDWORK_TEST_PROXY_PORT": str(proxy_port),
        "FIELDWORK_TEST_AGENT_PORT": str(agent_port),
        "FIELDWORK_DEMO_EMAIL": "operator@fieldwork.local",
        "FIELDWORK_DEMO_PASSWORD": "local-demo-only",
        "FIELDWORK_DEMO_NOTIFICATION": "false",
        "FIELDWORK_TEST_SUBNET": available_test_subnet(),
    }
)
AGENT_URL = f"http://127.0.0.1:{environment['FIELDWORK_TEST_AGENT_PORT']}"
PROXY_ADMIN_URL = f"http://127.0.0.1:{environment['FIELDWORK_TEST_PROXY_PORT']}"


def compose(*arguments: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        [
            "docker",
            "compose",
            "-f",
            "compose.yml",
            "-f",
            "compose.integration.yml",
            "--profile",
            "faults",
            "-p",
            PROJECT,
            *arguments,
        ],
        cwd=ROOT,
        env=environment,
        check=False,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    if check and result.returncode:
        raise RuntimeError(result.stdout)
    return result


def request(
    url: str, *, method: str = "GET", body: dict | None = None, cookie: str | None = None
) -> tuple[int, dict | str, str | None]:
    data = None if body is None else json.dumps(body).encode()
    headers = {"Content-Type": "application/json"} if body is not None else {}
    if cookie:
        headers["Cookie"] = cookie
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=5) as response:
            payload = response.read().decode()
            try:
                body_value = json.loads(payload) if payload else ""
            except json.JSONDecodeError:
                body_value = payload
            return (
                response.status,
                body_value,
                response.headers.get("Set-Cookie"),
            )
    except urllib.error.HTTPError as error:
        payload = error.read().decode()
        raise RuntimeError(f"{method} {url}: HTTP {error.code}: {payload}") from error


def wait_until(description: str, predicate, timeout: int = 60):
    deadline = time.monotonic() + timeout
    last_error = None
    while time.monotonic() < deadline:
        try:
            value = predicate()
            if value:
                return value
        except Exception as error:  # Services may still be starting.
            last_error = error
        time.sleep(0.5)
    raise TimeoutError(f"Timed out waiting for {description}: {last_error or 'condition not met'}")


def central_counts(work_order_id: str) -> tuple[int, int]:
    sql = (
        "SELECT "
        f"(SELECT COUNT(*) FROM work_orders WHERE id = '{work_order_id}'),"
        " (SELECT COUNT(*) FROM received_operations "
        f"WHERE payload->>'work_order_id' = '{work_order_id}');"
    )
    output = compose(
        "exec",
        "-T",
        "postgres",
        "psql",
        "-U",
        "fieldwork",
        "-d",
        "fieldwork",
        "-At",
        "-c",
        sql,
    ).stdout.strip()
    order_count, receipt_count = output.split("|")
    return int(order_count), int(receipt_count)


def login() -> str:
    status, _, set_cookie = request(
        f"{AGENT_URL}/api/v1/auth/login",
        method="POST",
        body={
            "login": environment["FIELDWORK_DEMO_EMAIL"],
            "password": environment["FIELDWORK_DEMO_PASSWORD"],
        },
    )
    assert status == 200 and set_cookie, "agent login did not return a session cookie"
    return set_cookie.split(";", 1)[0]


def work_order(cookie: str, work_order_id: str) -> dict:
    _, orders, _ = request(f"{AGENT_URL}/api/v1/work-orders", cookie=cookie)
    return next(order for order in orders if order["id"] == work_order_id)


def main() -> None:
    toxic_created = False
    try:
        for volume in (
            "fieldwork-integration-cargo-cache",
            "fieldwork-integration-target",
        ):
            subprocess.run(
                ["docker", "volume", "create", volume],
                cwd=ROOT,
                env=environment,
                check=True,
                stdout=subprocess.DEVNULL,
            )
        print(f"Starting isolated Compose project {PROJECT}...")
        compose("run", "--rm", "--no-deps", "central", "cargo", "build", "--workspace")
        compose("up", "--build", "-d", "postgres", "central", "toxiproxy")

        wait_until(
            "Toxiproxy admin API",
            lambda: request(f"{PROXY_ADMIN_URL}/proxies")[0] == 200,
        )
        request(
            f"{PROXY_ADMIN_URL}/proxies",
            method="POST",
            body={
                "name": "central",
                "listen": "0.0.0.0:8666",
                "upstream": "central:8000",
                "enabled": True,
            },
        )
        request(
            f"{PROXY_ADMIN_URL}/proxies/central/toxics",
            method="POST",
            body={
                "name": "drop-receipt",
                "type": "limit_data",
                "stream": "downstream",
                "toxicity": 1.0,
                "attributes": {"bytes": 0},
            },
        )
        toxic_created = True

        compose("up", "--build", "-d", "agent-1")
        wait_until(
            "branch agent health",
            lambda: request(f"{AGENT_URL}/health")[0] == 200,
            timeout=300,
        )
        cookie = login()
        description = f"Response-loss integration test {PROJECT}"
        _, created, _ = request(
            f"{AGENT_URL}/api/v1/work-orders",
            method="POST",
            cookie=cookie,
            body={"description": description},
        )
        work_order_id = created["id"]

        wait_until(
            "the central commit while its receipt is blocked",
            lambda: central_counts(work_order_id) == (1, 1),
        )
        print("Central committed one operation; its response is blocked by Toxiproxy.")
        assert work_order(cookie, work_order_id)["sync_status"] == "pending", (
            "agent confirmed an operation whose receipt should have been dropped"
        )

        compose("restart", "agent-1")
        wait_until(
            "agent restart",
            lambda: request(f"{AGENT_URL}/health")[0] == 200,
        )
        cookie = login()
        assert work_order(cookie, work_order_id)["sync_status"] == "pending"

        request(
            f"{PROXY_ADMIN_URL}/proxies/central/toxics/drop-receipt",
            method="DELETE",
        )
        toxic_created = False
        request(f"{AGENT_URL}/api/v1/sync", method="POST", cookie=cookie)

        wait_until(
            "local confirmation after retry",
            lambda: work_order(cookie, work_order_id)["sync_status"] == "confirmed",
        )
        assert central_counts(work_order_id) == (1, 1)
        print("PASS: agent restart preserved the outbox; retry confirmed exactly one central effect.")
    finally:
        if sys.exc_info()[0]:
            logs = compose("logs", "--tail=100", "postgres", "central", "toxiproxy", "agent-1", check=False)
            print(logs.stdout)
        if toxic_created:
            try:
                request(
                    f"{PROXY_ADMIN_URL}/proxies/central/toxics/drop-receipt",
                    method="DELETE",
                )
            except Exception:
                pass
        result = compose("down", "--volumes", "--remove-orphans", check=False)
        if result.returncode:
            print(result.stdout)
            raise RuntimeError("Could not clean up the isolated integration Compose project")


if __name__ == "__main__":
    main()
