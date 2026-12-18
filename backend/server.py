import base64
import json
import logging
import os
import re
import threading
import time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

HOST = "127.0.0.1"
PORT = 8000
DEFAULT_ALLOWED_ORIGINS = {"http://127.0.0.1:5500", "http://localhost:5500"}
ALLOWED_ORIGINS = {
    origin.strip()
    for origin in os.environ.get(
        "ALLOWED_ORIGINS", ",".join(DEFAULT_ALLOWED_ORIGINS)
    ).split(",")
    if origin.strip()
}
CONTRACT_ID_PATTERN = re.compile(r"^C[A-Z2-7]{55}$")
SPEC_PATH = Path(__file__).resolve().parent.parent / "sdk-ts" / "spec.json"
with SPEC_PATH.open(encoding="utf-8") as spec_file:
    ENTRYPOINTS = [entrypoint["name"] for entrypoint in json.load(spec_file)["entrypoints"]]

# Optional bearer token guarding /metrics. When unset, /metrics is scrape-only
# (no auth) and is never logged as an escrow summary.
METRICS_TOKEN = os.environ.get("METRICS_TOKEN", "").strip()
HTTP_LATENCY_BUCKETS = (0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0)


def _escape_label_value(value):
    return str(value).replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


def _format_labels(labels):
    if not labels:
        return ""
    parts = [
        f'{key}="{_escape_label_value(value)}"'
        for key, value in sorted(labels.items())
    ]
    return "{" + ",".join(parts) + "}"


class MetricsRegistry:
    """Dependency-light in-process Prometheus metrics registry.

    Supports counters, gauges and histograms with labels and renders the
    Prometheus text exposition format (version 0.0.4).
    """

    def __init__(self):
        self._lock = threading.Lock()
        self._metrics = {}
        self._order = []

    def _declare(self, name, kind, help_text, label_names=()):
        with self._lock:
            if name not in self._metrics:
                self._metrics[name] = {
                    "kind": kind,
                    "help": help_text,
                    "label_names": tuple(label_names),
                    "series": {},
                }
                self._order.append(name)

    def _key(self, name, labels):
        label_names = self._metrics[name]["label_names"]
        return tuple((label, str(labels.get(label, ""))) for label in label_names)

    def declare_counter(self, name, help_text, label_names=()):
        self._declare(name, "counter", help_text, label_names)

    def declare_gauge(self, name, help_text, label_names=()):
        self._declare(name, "gauge", help_text, label_names)

    def declare_histogram(self, name, help_text, label_names=(), buckets=HTTP_LATENCY_BUCKETS):
        self._declare(name, "histogram", help_text, label_names)
        with self._lock:
            self._metrics[name]["buckets"] = tuple(sorted(buckets))

    def inc_counter(self, name, labels=None, amount=1):
        labels = labels or {}
        with self._lock:
            metric = self._metrics[name]
            key = self._key(name, labels)
            series = metric["series"].setdefault(key, {"value": 0.0})
            series["value"] += amount

    def set_gauge(self, name, value, labels=None):
        labels = labels or {}
        with self._lock:
            metric = self._metrics[name]
            key = self._key(name, labels)
            metric["series"].setdefault(key, {"value": 0.0})["value"] = float(value)

    def observe_histogram(self, name, value, labels=None):
        labels = labels or {}
        with self._lock:
            metric = self._metrics[name]
            key = self._key(name, labels)
            series = metric["series"].setdefault(
                key,
                {
                    "count": 0,
                    "sum": 0.0,
                    "buckets": [0] * len(metric["buckets"]),
                },
            )
            series["count"] += 1
            series["sum"] += float(value)
            for index, bound in enumerate(metric["buckets"]):
                if value <= bound:
                    series["buckets"][index] += 1

    def render(self):
        lines = []
        with self._lock:
            for name in self._order:
                metric = self._metrics[name]
                kind = metric["kind"]
                lines.append(f"# HELP {name} {metric['help']}")
                lines.append(f"# TYPE {name} {kind}")
                for key, series in metric["series"].items():
                    labels = dict(key)
                    if kind == "histogram":
                        buckets = metric["buckets"]
                        for index, bound in enumerate(buckets):
                            bucket_labels = dict(labels)
                            bucket_labels["le"] = repr(float(bound))
                            lines.append(
                                f"{name}_bucket{_format_labels(bucket_labels)} "
                                f"{series['buckets'][index]}"
                            )
                        inf_labels = dict(labels)
                        inf_labels["le"] = "+Inf"
                        lines.append(
                            f"{name}_bucket{_format_labels(inf_labels)} {series['count']}"
                        )
                        lines.append(
                            f"{name}_sum{_format_labels(labels)} {series['sum']}"
                        )
                        lines.append(
                            f"{name}_count{_format_labels(labels)} {series['count']}"
                        )
                    else:
                        lines.append(
                            f"{name}{_format_labels(labels)} {series['value']}"
                        )
        return "\n".join(lines) + "\n"


METRICS = MetricsRegistry()
METRICS.declare_counter(
    "karis_ingestion_events_total",
    "Ingestion events processed, by outcome (applied, dropped, backfill).",
    ("outcome",),
)
METRICS.declare_gauge(
    "karis_ingestion_cursor_lag_ledgers",
    "Number of ledgers the ingestion cursor lags behind the chain tip.",
)
METRICS.declare_counter(
    "karis_indexer_ingestion_events_total",
    "Indexer events processed, by outcome (applied, dropped).",
    ("outcome",),
)
METRICS.declare_counter(
    "karis_indexer_dedupe_drops_total",
    "Events skipped because their ledger, transaction hash and event index were applied.",
)
METRICS.declare_counter(
    "karis_indexer_backfill_events_total",
    "Events processed during ledger-gap backfill, by outcome.",
    ("outcome",),
)
METRICS.declare_counter(
    "karis_indexer_backfill_runs_total",
    "Ledger-gap backfill runs, by outcome (started, completed, failed).",
    ("outcome",),
)
METRICS.declare_gauge(
    "karis_indexer_cursor_ledger",
    "Last ledger atomically committed with event projections.",
)
METRICS.declare_gauge(
    "karis_indexer_chainhead_ledger",
    "Latest ledger reported by the indexer's RPC provider.",
)
METRICS.declare_gauge(
    "karis_indexer_cursor_lag_ledgers",
    "Number of ledgers between the RPC chainhead and durable cursor.",
)
METRICS.declare_gauge(
    "karis_indexer_backfill_mode",
    "Whether the indexer is backfilling a detected ledger gap (0=no, 1=yes).",
)
METRICS.declare_gauge(
    "karis_indexer_backfill_progress_ledger",
    "Highest ledger confirmed during the current gap backfill.",
)
METRICS.declare_counter(
    "karis_rpc_retries_total",
    "Soroban RPC retry attempts, by method.",
    ("method",),
)
METRICS.declare_gauge(
    "karis_rpc_circuit_breaker_state",
    "Circuit breaker state per RPC method (0=closed, 1=half-open, 2=open).",
    ("method",),
)
METRICS.declare_counter(
    "karis_http_requests_total",
    "HTTP requests handled, by route, method and status code.",
    ("route", "method", "status"),
)
METRICS.declare_histogram(
    "karis_http_request_duration_seconds",
    "HTTP request latency in seconds, by route and method.",
    ("route", "method"),
)
METRICS.declare_counter(
    "karis_contract_errors_total",
    "Contract error responses, by route and error code.",
    ("route", "code"),
)
METRICS.declare_gauge(
    "karis_health_alert_state",
    "Active health alert state per alert name (0=ok, 1=warning, 2=critical).",
    ("alert",),
)


def _route_label(path):
    if re.fullmatch(r"/api/contracts/[^/]+/summary", path):
        return "/api/contracts/{contract_id}/summary"
    return path


def _record_ingestion(outcome, amount=1):
    METRICS.inc_counter("karis_ingestion_events_total", {"outcome": outcome}, amount)


def _record_rpc_retry(method="get_escrow_summary"):
    METRICS.inc_counter("karis_rpc_retries_total", {"method": method})


def _set_circuit_breaker_state(state, method="get_escrow_summary"):
    METRICS.set_gauge(
        "karis_rpc_circuit_breaker_state", state, {"method": method}
    )


def _record_contract_error(route, code):
    METRICS.inc_counter(
        "karis_contract_errors_total", {"route": route, "code": str(code)}
    )


def _log_escrow_summary(contract_id, status):
    level = "error" if status >= 500 else "warn" if status >= 400 else "info"
    record = {
        "timestamp": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
        "level": level,
        "event": "escrow.summary",
        "escrow_id": contract_id,
        "status": status,
    }
    log_level = (
        logging.ERROR
        if status >= 500
        else logging.WARNING
        if status >= 400
        else logging.INFO
    )
    logging.getLogger("karis_ky.backend").log(
        log_level, json.dumps(record, separators=(",", ":"))
    )


def _read_escrow_summary(contract_id):
    from stellar_sdk import Keypair
    from stellar_sdk.contract import ContractClient

    source = Keypair.random().public_key
    client = ContractClient(
        contract_id, CONFIG.soroban_rpc_url, CONFIG.soroban_network_passphrase
    )
    return client.invoke("get_escrow_summary", [], source=source)


def _is_unknown_contract_error(error):
    return re.search(
        r"contract.*(?:not found|does not exist|missing)|"
        r"(?:not found|does not exist).*contract|missingvalue",
        str(error),
        re.IGNORECASE,
    ) is not None


def _is_valid_contract_id(contract_id):
    if not CONTRACT_ID_PATTERN.fullmatch(contract_id):
        return False
    from stellar_sdk import StrKey

    return StrKey.is_valid_contract(contract_id)


class Handler(BaseHTTPRequestHandler):
    def _send_json(self, status, payload, route=None):
        path = urlsplit(self.path).path
        summary_match = re.fullmatch(r"/api/contracts/([^/]+)/summary", path)
        if summary_match:
            _log_escrow_summary(summary_match.group(1), status)
        if route is None:
            route = _route_label(path)
        METRICS.inc_counter(
            "karis_http_requests_total",
            {"route": route, "method": self.command, "status": str(status)},
        )
        body = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Vary", "Origin")
        origin = self.headers.get("Origin")
        if origin in ALLOWED_ORIGINS:
            self.send_header("Access-Control-Allow-Origin", origin)
        self.end_headers()
        self.wfile.write(body)

    def _send_metrics(self):
        # Scrape-only endpoint: never logged as an escrow summary.
        if METRICS_TOKEN:
            auth = self.headers.get("Authorization", "")
            if auth != f"Bearer {METRICS_TOKEN}":
                METRICS.inc_counter(
                    "karis_http_requests_total",
                    {"route": "/metrics", "method": self.command, "status": "401"},
                )
                body = b"unauthorized\n"
                self.send_response(401)
                self.send_header("Content-Type", "text/plain; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
        body = METRICS.render().encode("utf-8")
        METRICS.inc_counter(
            "karis_http_requests_total",
            {"route": "/metrics", "method": self.command, "status": "200"},
        )
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; version=0.0.4; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        started = time.perf_counter()
        path = urlsplit(self.path).path
        route = _route_label(path)
        try:
            if path == "/metrics":
                self._send_metrics()
                return

            if path == "/api/health":
                self._send_json(200, {
                    "status": "ok",
                    "service": "karis-ky-backend",
                    "contracts": ["escrow"]
                })
                return

            if path == "/api/contract-summary":
                self._send_json(200, {
                    "name": "karis-ky Escrow Contracts",
                    "description": "Soroban smart contracts for invoice liquidity on Stellar.",
                    "entrypoints": ENTRYPOINTS
                })
                return

            summary_match = re.fullmatch(r"/api/contracts/([^/]+)/summary", path)
            if summary_match:
                contract_id = summary_match.group(1)
                if not _is_valid_contract_id(contract_id):
                    _record_contract_error(route, "invalid_contract_id")
                    self._send_json(400, {"error": "invalid contract ID"})
                    return
                try:
                    summary = _read_escrow_summary(contract_id)
                    self._send_json(200, {"contractId": contract_id, "summary": summary})
                except Exception as error:
                    status = 404 if _is_unknown_contract_error(error) else 502
                    message = "contract not found" if status == 404 else "Soroban RPC request failed"
                    code = "contract_not_found" if status == 404 else "rpc_failure"
                    _record_contract_error(route, code)
                    self._send_json(status, {"error": message})
                return

            self._send_json(404, {"error": "not found"})
        finally:
            METRICS.observe_histogram(
                "karis_http_request_duration_seconds",
                time.perf_counter() - started,
                {"route": route, "method": self.command},
            )

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Vary", "Origin")
        origin = self.headers.get("Origin")
        if origin in ALLOWED_ORIGINS:
            self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Access-Control-Allow-Methods", "GET, OPTIONS")
        self.send_header("Content-Length", "0")
        self.end_headers()


if __name__ == "__main__":
    logging.basicConfig(level=logging.INFO, format="%(message)s")
    _set_circuit_breaker_state(0)
    server = HTTPServer((HOST, PORT), Handler)
    print(f"Backend listening on http://{HOST}:{PORT}")
    server.serve_forever()
