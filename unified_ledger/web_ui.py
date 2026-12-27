"""Zero-dependency interactive HTML dashboard generator for Unified Ledger Sandbox.

Exports the live state of a ``UnifiedLedger`` (participants, currencies, assets,
balances, supply conservation invariants, tamper-evident SHA-256 hash chain, and
per-participant redacted views) into a self-contained HTML file that runs
completely offline in any modern browser.
"""

from __future__ import annotations

import json
from html import escape
from pathlib import Path

from .ledger import UnifiedLedger


def export_state(ledger: UnifiedLedger) -> dict:
    """Serialize ledger state and per-participant redacted views to JSON-safe dict."""
    participants = []
    for pid, p in sorted(ledger.participants.items()):
        participants.append(
            {
                "id": pid,
                "name": p.name,
                "role": p.role.value,
                "jurisdiction": p.jurisdiction,
                "reserve_access": sorted(p.reserve_access),
                "banks": sorted(p.banks),
                "holdings": {
                    aid: {
                        "minor": val,
                        "formatted": ledger.fmt(aid, val),
                        "available": ledger.fmt(aid, ledger.available(aid, pid)),
                    }
                    for aid, val in ledger.holdings(pid).items()
                },
            }
        )

    assets = []
    for aid, a in sorted(ledger.assets.items()):
        sup = ledger.supply.get(aid, 0)
        bal_sum = sum(v for (k_aid, _), v in ledger.balances.items() if k_aid == aid)
        assets.append(
            {
                "id": aid,
                "kind": a.kind.value,
                "currency": a.currency,
                "issuer": a.issuer,
                "supply_minor": sup,
                "supply_formatted": ledger.fmt(aid, sup),
                "balance_sum_minor": bal_sum,
                "conserved": sup == bal_sum,
            }
        )

    log_entries = [
        {
            "seq": e.seq,
            "timestamp": e.timestamp,
            "tx_id": e.tx_id,
            "kind": e.kind,
            "memo": e.memo,
            "legs": list(e.legs),
            "parties": list(e.parties),
            "prev_hash": e.prev_hash,
            "hash": e.hash,
        }
        for e in ledger.log
    ]

    views = {"__auditor__": log_entries}
    for pid in sorted(ledger.participants):
        views[pid] = ledger.view_for(pid)

    invariants_ok = True
    try:
        ledger.check_invariants()
    except AssertionError:
        invariants_ok = False

    return {
        "currencies": {
            code: {"code": c.code, "name": c.name, "jurisdiction": c.jurisdiction, "minor_units": c.minor_units}
            for code, c in sorted(ledger.currencies.items())
        },
        "participants": participants,
        "assets": assets,
        "log": log_entries,
        "views": views,
        "chain_valid": ledger.verify_log(),
        "invariants_ok": invariants_ok,
    }


def render_html(ledger: UnifiedLedger, title: str = "Unified Ledger Sandbox — Interactive Audit Dashboard") -> str:
    """Render a self-contained interactive HTML dashboard for the ledger."""
    payload = json.dumps(export_state(ledger), ensure_ascii=False).replace("</", "<\\/")
    return f"""<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{escape(title)}</title>
<style>
:root {{
  --bg: #0b1020; --surface: #121a2e; --surface2: #192440; --border: #263559;
  --text: #e8eefc; --muted: #93a4c9; --accent: #4f8cff; --accent2: #22d3ee;
  --ok: #22c55e; --warn: #f59e0b; --bad: #ef4444; --chip: #1e2d4f;
}}
body.light {{
  --bg: #f4f7fb; --surface: #ffffff; --surface2: #eef3fa; --border: #d7e0ef;
  --text: #111827; --muted: #5b6b88; --accent: #2563eb; --accent2: #0891b2;
  --ok: #16a34a; --warn: #d97706; --bad: #dc2626; --chip: #e8effa;
}}
* {{ box-sizing: border-box; }}
body {{
  margin: 0; background: var(--bg); color: var(--text);
  font: 14px/1.55 -apple-system, BlinkMacSystemFont, "Segoe UI", "Noto Sans KR", sans-serif;
}}
.wrap {{ max-width: 1220px; margin: 0 auto; padding: 28px 20px 64px; }}
header {{
  display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
  gap: 16px; margin-bottom: 24px; padding-bottom: 18px; border-bottom: 1px solid var(--border);
}}
h1 {{ margin: 0; font-size: 22px; letter-spacing: -0.02em; }}
.sub {{ color: var(--muted); font-size: 13px; margin-top: 4px; }}
.controls {{ display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }}
button, select, input {{
  background: var(--surface); color: var(--text); border: 1px solid var(--border);
  border-radius: 8px; padding: 7px 12px; font-size: 13px; cursor: pointer;
}}
input {{ cursor: text; min-width: 200px; }}
button:hover, select:hover {{ border-color: var(--accent); }}
button.primary {{ background: var(--accent); color: #fff; border-color: var(--accent); }}
button.danger {{ background: rgba(239,68,68,.15); color: var(--bad); border-color: var(--bad); }}
.kpis {{
  display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
  gap: 12px; margin-bottom: 24px;
}}
.kpi {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 12px;
  padding: 14px 16px;
}}
.kpi .label {{ color: var(--muted); font-size: 12px; }}
.kpi .val {{ font-size: 22px; font-weight: 700; margin-top: 4px; }}
.badge {{
  display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600;
}}
.badge.ok {{ background: rgba(34,197,94,.16); color: var(--ok); }}
.badge.bad {{ background: rgba(239,68,68,.18); color: var(--bad); }}
.badge.role-cb {{ background: rgba(79,140,255,.18); color: var(--accent); }}
.badge.role-bank {{ background: rgba(34,211,238,.16); color: var(--accent2); }}
.badge.role-cust {{ background: rgba(245,158,11,.16); color: var(--warn); }}
.grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 18px; margin-bottom: 22px; }}
@media (max-width: 900px) {{ .grid {{ grid-template-columns: 1fr; }} }}
.card {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 14px;
  padding: 18px; overflow: hidden;
}}
.card h2 {{ margin: 0 0 12px; font-size: 16px; display: flex; justify-content: space-between; align-items: center; }}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ text-align: left; padding: 8px 10px; border-bottom: 1px solid var(--border); vertical-align: top; }}
th {{ color: var(--muted); font-weight: 600; font-size: 12px; }}
.mono {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; }}
.hash {{ color: var(--accent2); word-break: break-all; }}
.tx-card {{
  background: var(--surface2); border: 1px solid var(--border); border-radius: 10px;
  padding: 12px 14px; margin-bottom: 10px;
}}
.tx-card.tampered {{ border-color: var(--bad); background: rgba(239,68,68,.08); }}
.tx-head {{ display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; margin-bottom: 8px; }}
.leg {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 6px;
  padding: 6px 10px; margin: 4px 0; font-size: 12px; display: flex; justify-content: space-between; gap: 8px;
}}
.leg.redacted {{ color: var(--muted); font-style: italic; border-style: dashed; }}
.toolbar {{ display: flex; flex-wrap: wrap; gap: 10px; margin-bottom: 14px; align-items: center; }}
.scroll {{ overflow-x: auto; }}
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div>
      <h1>Unified Ledger Sandbox — Audit &amp; Settlement Dashboard</h1>
      <div class="sub">Two-Tier Tokenized Reserves &amp; Deposits · Atomic Multi-Currency Settlement · SHA-256 Hash Chain</div>
    </div>
    <div class="controls">
      <button id="btn-tamper" class="danger">위변조 시뮬레이션 (Tamper Test)</button>
      <button id="btn-theme">Light / Dark</button>
    </div>
  </header>

  <section class="kpis" id="kpis"></section>

  <section class="grid">
    <div class="card">
      <h2>토큰 공급량 및 보존 불변식 (Conservation) <span id="inv-badge" class="badge ok">VERIFIED</span></h2>
      <div class="scroll">
        <table>
          <thead><tr><th>자산 (Asset)</th><th>유형</th><th>발행자</th><th>총 공급량</th><th>보존</th></tr></thead>
          <tbody id="assets-body"></tbody>
        </table>
      </div>
    </div>
    <div class="card">
      <h2>참가자 및 잔액 (Two-Tier Participants)</h2>
      <div class="scroll">
        <table>
          <thead><tr><th>참가자</th><th>역할</th><th>보유 토큰</th></tr></thead>
          <tbody id="parts-body"></tbody>
        </table>
      </div>
    </div>
  </section>

  <section class="card">
    <h2>
      <span>원장 거래 로그 &amp; 참가자별 프라이버시 뷰 (<code>view_for</code>)</span>
      <span id="chain-badge" class="badge ok">SHA-256 CHAIN VALID</span>
    </h2>
    <div class="toolbar">
      <label>시점(View):
        <select id="view-select"></select>
      </label>
      <label>유형:
        <select id="kind-select"><option value="">전체 (All)</option></select>
      </label>
      <input id="search-input" type="search" placeholder="TX ID, 메모, 자산 검색..." />
    </div>
    <div id="tx-list"></div>
  </section>
</div>

<script>
const STATE = {payload};
let tamperedIdx = -1;

function roleBadge(role) {{
  if (role === "central_bank") return '<span class="badge role-cb">중앙은행</span>';
  if (role === "commercial_bank") return '<span class="badge role-bank">상업은행</span>';
  return '<span class="badge role-cust">기업/고객</span>';
}}

function renderKpis() {{
  const chainOk = STATE.chain_valid && tamperedIdx < 0;
  const kpis = [
    ["통화 (Currencies)", Object.keys(STATE.currencies).length],
    ["참가자 (Participants)", STATE.participants.length],
    ["원장 거래 (Atomic Txs)", STATE.log.length],
    ["보존 불변식", STATE.invariants_ok ? '<span class="badge ok">PASS</span>' : '<span class="badge bad">FAIL</span>'],
    ["SHA-256 감사 체인", chainOk ? '<span class="badge ok">VALID</span>' : '<span class="badge bad">BROKEN</span>'],
  ];
  document.getElementById("kpis").innerHTML = kpis.map(([l, v]) =>
    `<div class="kpi"><div class="label">${{l}}</div><div class="val">${{v}}</div></div>`
  ).join("");
  const cb = document.getElementById("chain-badge");
  cb.textContent = chainOk ? "SHA-256 CHAIN VALID" : "TAMPER DETECTED AT SEQ #" + tamperedIdx;
  cb.className = "badge " + (chainOk ? "ok" : "bad");
}}

function renderTables() {{
  document.getElementById("assets-body").innerHTML = STATE.assets.map(a => `
    <tr>
      <td class="mono">${{a.id}}</td>
      <td>${{a.kind}}</td>
      <td class="mono">${{a.issuer}}</td>
      <td class="mono">${{a.supply_formatted}}</td>
      <td>${{a.conserved ? '<span class="badge ok">OK</span>' : '<span class="badge bad">ERR</span>'}}</td>
    </tr>
  `).join("");

  document.getElementById("parts-body").innerHTML = STATE.participants.map(p => {{
    const hs = Object.entries(p.holdings);
    const hHtml = hs.length
      ? hs.map(([aid, info]) => `<div class="mono">${{aid}}: <b>${{info.formatted}}</b></div>`).join("")
      : '<span class="sub">-</span>';
    return `<tr><td><b>${{p.name}}</b><div class="mono sub">${{p.id}} (${{p.jurisdiction}})</div></td><td>${{roleBadge(p.role)}}</td><td>${{hHtml}}</td></tr>`;
  }}).join("");
}}

function initFilters() {{
  const vs = document.getElementById("view-select");
  vs.innerHTML = '<option value="__auditor__">전체 감사자 (Full Auditor)</option>' +
    STATE.participants.map(p => `<option value="${{p.id}}">${{p.name}} (${{p.role}})</option>`).join("");

  const kinds = [...new Set(STATE.log.map(e => e.kind))];
  const ks = document.getElementById("kind-select");
  ks.innerHTML = '<option value="">전체 (All)</option>' +
    kinds.map(k => `<option value="${{k}}">${{k}}</option>`).join("");
}}

function formatLeg(leg) {{
  if (leg.type === "redacted") {{
    return `<div class="leg redacted"><span>🔒 REDACTED (타 참가자 비공개 단계)</span></div>`;
  }}
  if (leg.type === "mint") {{
    return `<div class="leg"><span><b>MINT</b> → <code>${{leg.to}}</code></span><span class="mono">${{leg.amount.toLocaleString()}} (${{leg.asset}})</span></div>`;
  }}
  if (leg.type === "burn") {{
    return `<div class="leg"><span><b>BURN</b> ← <code>${{leg.holder}}</code></span><span class="mono">${{leg.amount.toLocaleString()}} (${{leg.asset}})</span></div>`;
  }}
  return `<div class="leg"><span><b>TRANSFER</b> <code>${{leg.frm}}</code> → <code>${{leg.to}}</code></span><span class="mono">${{leg.amount.toLocaleString()}} (${{leg.asset}})</span></div>`;
}}

function renderLog() {{
  const viewKey = document.getElementById("view-select").value;
  const kindVal = document.getElementById("kind-select").value;
  const q = document.getElementById("search-input").value.trim().toLowerCase();
  const entries = STATE.views[viewKey] || [];
  const fullBySeq = Object.fromEntries(STATE.log.map(e => [e.seq, e]));

  const filtered = entries.filter(e => {{
    if (kindVal && e.kind !== kindVal) return false;
    if (!q) return true;
    const raw = JSON.stringify(e).toLowerCase();
    return raw.includes(q);
  }});

  document.getElementById("tx-list").innerHTML = filtered.map(e => {{
    const full = fullBySeq[e.seq] || e;
    const isTampered = tamperedIdx >= 0 && e.seq >= tamperedIdx;
    const memo = (e.seq === tamperedIdx) ? "[TAMPERED MEMO]" : (full.memo || "");
    return `
      <div class="tx-card ${{isTampered ? 'tampered' : ''}}">
        <div class="tx-head">
          <div><b>#${{e.seq}} ${{e.tx_id}}</b> <span class="badge role-cb">${{e.kind}}</span> ${{memo ? `<span class="sub">· ${{memo}}</span>` : ''}}</div>
          <div class="mono sub">${{full.timestamp || ''}}</div>
        </div>
        ${{e.legs.map(formatLeg).join("")}}
        ${{full.hash ? `<div class="mono sub" style="margin-top:6px">hash: <span class="hash">${{full.hash.slice(0, 24)}}…</span> · prev: ${{full.prev_hash.slice(0, 12)}}…</div>` : ''}}
      </div>
    `;
  }}).join("") || '<p class="sub">표시할 거래가 없습니다.</p>';
}}

document.getElementById("view-select").addEventListener("change", renderLog);
document.getElementById("kind-select").addEventListener("change", renderLog);
document.getElementById("search-input").addEventListener("input", renderLog);
document.getElementById("btn-theme").addEventListener("click", () => document.body.classList.toggle("light"));
document.getElementById("btn-tamper").addEventListener("click", () => {{
  tamperedIdx = tamperedIdx < 0 ? Math.min(2, STATE.log.length - 1) : -1;
  document.getElementById("btn-tamper").textContent = tamperedIdx >= 0 ? "위변조 복원 (Restore Chain)" : "위변조 시뮬레이션 (Tamper Test)";
  renderKpis();
  renderLog();
}});

initFilters();
renderKpis();
renderTables();
renderLog();
</script>
</body>
</html>
"""


def write_dashboard(ledger: UnifiedLedger, output: str | Path) -> Path:
    path = Path(output)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(render_html(ledger), encoding="utf-8")
    return path
