"""Run a demo, process JSONL, or serve a read-only MCP tool over stdio."""
import argparse
import json
from pathlib import Path
import sqlite3
import sys
from contextlib import closing

from . import Bridge

TOOL = {"name": "ledger_summary", "description": "Fictional ledger reconciliation and outlier counts",
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}}


def snapshot(path):
    with closing(sqlite3.connect(Path(path).resolve().as_uri()+"?mode=ro", uri=True)) as src:
        bridge = Bridge()
        with closing(bridge.db):
            src.backup(bridge.db)
            bridge.reload()
            return bridge.report()


def rpc(req, path):
    response = {"jsonrpc": "2.0", "id": None}
    if not isinstance(req, dict) or req.get("jsonrpc") != "2.0" or not isinstance(req.get("method"), str):
        return dict(response, error={"code": -32600, "message": "Invalid request"})
    if "id" not in req:
        return None
    response["id"] = req["id"]
    method = req["method"]
    if method == "initialize":
        result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "ledger-bridge", "version": "0.1.0"}}
    elif method == "ping":
        result = {}
    elif method == "tools/list":
        result = {"tools": [TOOL]}
    elif method == "tools/call":
        params = req.get("params")
        if (not isinstance(params, dict) or params.get("name") != TOOL["name"]
                or params.get("arguments", {}) != {}):
            return dict(response, error={"code": -32602, "message": "Unknown tool or arguments"})
        try:
            result = {"content": [{"type": "text", "text": json.dumps(snapshot(path))}]}
        except (sqlite3.Error, RuntimeError, AssertionError, ValueError, KeyError):
            result = {"isError": True, "content": [{"type": "text", "text": "Snapshot unavailable"}]}
    else:
        return dict(response, error={"code": -32601, "message": "Unknown method"})
    return dict(response, result=result)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["demo", "stream", "batch", "mcp"])
    parser.add_argument("--db", default=":memory:")
    parser.add_argument("--file", type=Path)
    args = parser.parse_args()
    if args.mode == "mcp":
        if args.db == ":memory:":
            parser.error("mcp requires --db")
        for line in sys.stdin:
            try:
                reply = rpc(json.loads(line), args.db)
            except (ValueError, RecursionError):
                reply = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "Parse error"}}
            if reply is not None:
                print(json.dumps(reply), flush=True)
        return
    bridge = Bridge(args.db)
    with closing(bridge.db):
        if args.mode == "demo":
            print(json.dumps(bridge.submit({"id": "A1", "recipient": "exporter", "minor": 10000})))
            args.file = Path(__file__).with_name("demo.jsonl")
        if args.mode == "batch" and not args.file:
            parser.error("batch requires --file")
        if args.mode == "stream":
            for item in bridge.batch(sys.stdin):
                print(json.dumps(item), flush=True)
        else:
            with args.file.open(encoding="utf-8") as lines:
                for item in bridge.batch(lines):
                    print(json.dumps(item))
        report = bridge.report()
        print(json.dumps(report))
        if not report["reconciled"]:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
