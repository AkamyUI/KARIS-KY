import base64
import json
import logging
import re
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from backend.config import CONTRACT_ID_PATTERN, load_config

CONFIG = load_config()
HOST = CONFIG.host
PORT = CONFIG.port
ALLOWED_ORIGINS = CONFIG.allowed_origins
SPEC_PATH = Path(__file__).resolve().parent.parent / "sdk-ts" / "spec.json"
with SPEC_PATH.open(encoding="utf-8") as spec_file:
    ENTRYPOINTS = [entrypoint["name"] for entrypoint in json.load(spec_file)["entrypoints"]]

# Cursor pagination contract (see backend/README.md):
# - Cursors are opaque base64url-encoded JSON objects without padding.
# - Ordering is descending by (ledger, tx_index, event_index) for history and
#   descending by (ledger, tx_index) for aggregates; the cursor stores the last
#   returned tuple and the next page resumes strictly after it.
# - Ties are broken by the full tuple, so concurrent writes never reorder or
#   duplicate already-returned entries.
CURSOR_VERSION = 1
DEFAULT_PAGE_LIMIT = 20
MAX_PAGE_LIMIT = 100


def encode_cursor(payload):
    raw = json.dumps(payload, separators=(",", ":"), sort_keys=True).encode("utf-8")
    return base64.urlsafe_b64encode(raw).decode("ascii").rstrip("=")


def decode_cursor(token):
    if not isinstance(token, str) or not token:
        raise ValueError("cursor must be a non-empty string")
    padded = token + "=" * (-len(token) % 4)
    try:
        raw = base64.urlsafe_b64decode(padded.encode("ascii"))
        payload = json.loads(raw.decode("utf-8"))
    except Exception as error:
        raise ValueError("cursor is not a valid opaque token") from error
    if not isinstance(payload, dict) or payload.get("v") != CURSOR_VERSION:
        raise ValueError("unsupported cursor version")
    return payload


def _parse_limit(query):
    raw = query.get("limit", [str(DEFAULT_PAGE_LIMIT)])[0]
    try:
        limit = int(raw)
    except (TypeError, ValueError):
        raise ValueError("limit must be an integer")
    if limit < 1 or limit > MAX_PAGE_LIMIT:
        raise ValueError(f"limit must be between 1 and {MAX_PAGE_LIMIT}")
    return limit


def _paginate(records, cursor_key, query):
    """Apply the shared cursor pagination convention to a descending record list."""
    limit = _parse_limit(query)
    cursor_token = query.get("cursor", [None])[0]
    start = 0
    if cursor_token is not None:
        cursor = decode_cursor(cursor_token)
        if cursor.get("k") != cursor_key:
            raise ValueError("cursor does not match this endpoint")
        anchor = tuple(cursor.get("p", []))
        for index, record in enumerate(records):
            if tuple(record["_key"]) < anchor:
                start = index
                break
        else:
            start = len(records)
    page = records[start:start + limit]
    next_cursor = None
    if start + limit < len(records) and page:
        next_cursor = encode_cursor({
            "v": CURSOR_VERSION,
            "k": cursor_key,
            "p": list(page[-1]["_key"]),
        })
    return page, next_cursor


def _read_investor_history(contract_id, investor, cursor=None, limit=DEFAULT_PAGE_LIMIT):
    """Single-read paginated history getter aligned with the contract-side getter."""
    from stellar_sdk import Keypair
    from stellar_sdk.contract import ContractClient

    source = Keypair.random().public_key
    client = ContractClient(
        contract_id, CONFIG.soroban_rpc_url, CONFIG.soroban_network_passphrase
    )
    args = [investor]
    if cursor is not None:
        args.append(cursor)
    args.append(limit)
    return client.invoke("get_investor_history", args, source=source)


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
    def _send_json(self, status, payload):
        summary_match = re.fullmatch(
            r"/api/contracts/([^/]+)/summary", urlsplit(self.path).path
        )
        if summary_match:
            _log_escrow_summary(summary_match.group(1), status)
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

    def do_GET(self):
        split = urlsplit(self.path)
        path = split.path
        query = parse_qs(split.query)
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
                self._send_json(400, {"error": "invalid contract ID"})
                return
            try:
                summary = _read_escrow_summary(contract_id)
                self._send_json(200, {"contractId": contract_id, "summary": summary})
            except Exception as error:
                status = 404 if _is_unknown_contract_error(error) else 502
                message = "contract not found" if status == 404 else "Soroban RPC request failed"
                self._send_json(status, {"error": message})
            return

        history_match = re.fullmatch(
            r"/api/contracts/([^/]+)/investors/([^/]+)/history", path
        )
        if history_match:
            contract_id, investor = history_match.group(1), history_match.group(2)
            if not _is_valid_contract_id(contract_id):
                self._send_json(400, {"error": "invalid contract ID"})
                return
            try:
                limit = _parse_limit(query)
                cursor_token = query.get("cursor", [None])[0]
                if cursor_token is not None:
                    decode_cursor(cursor_token)
                records = _read_investor_history(
                    contract_id, investor, cursor=cursor_token, limit=limit
                )
                items = sorted(
                    records, key=lambda r: tuple(r["_key"]), reverse=True
                )
                page, next_cursor = _paginate(items, "investor_history", query)
                self._send_json(200, {
                    "contractId": contract_id,
                    "investor": investor,
                    "items": [{k: v for k, v in item.items() if k != "_key"} for item in page],
                    "nextCursor": next_cursor,
                })
            except ValueError as error:
                self._send_json(400, {"error": str(error)})
            except Exception as error:
                status = 404 if _is_unknown_contract_error(error) else 502
                message = "contract not found" if status == 404 else "Soroban RPC request failed"
                self._send_json(status, {"error": message})
            return

        aggregate_match = re.fullmatch(r"/api/contracts/([^/]+)/aggregates", path)
        if aggregate_match:
            contract_id = aggregate_match.group(1)
            if not _is_valid_contract_id(contract_id):
                self._send_json(400, {"error": "invalid contract ID"})
                return
            try:
                summary = _read_escrow_summary(contract_id)
                records = summary.get("aggregates", [])
                items = sorted(
                    records, key=lambda r: tuple(r["_key"]), reverse=True
                )
                page, next_cursor = _paginate(items, "aggregates", query)
                self._send_json(200, {
                    "contractId": contract_id,
                    "items": [{k: v for k, v in item.items() if k != "_key"} for item in page],
                    "nextCursor": next_cursor,
                })
            except ValueError as error:
                self._send_json(400, {"error": str(error)})
            except Exception as error:
                status = 404 if _is_unknown_contract_error(error) else 502
                message = "contract not found" if status == 404 else "Soroban RPC request failed"
                self._send_json(status, {"error": message})
            return

        self._send_json(404, {"error": "not found"})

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
    server = HTTPServer((HOST, PORT), Handler)
    print(f"Backend listening on http://{HOST}:{PORT}")
    server.serve_forever()
