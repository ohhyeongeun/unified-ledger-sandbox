"""Walk through the sandbox, step by step.

    python -m unified_ledger            # Korean
    python -m unified_ledger --lang en  # English
"""

from __future__ import annotations

import argparse
from datetime import timedelta

from .contracts import ConditionalPayment, EventBoard
from .crossborder import plan_cross_border_payment, plan_pvp
from .errors import LedgerError
from .legacy import run_sequentially
from .world import (
    CB_NIMBARA,
    DRIFTWOOD,
    FIREFLY,
    KESTREL,
    LANTERN,
    LUMA,
    MOONMOSS,
    NIMB,
    POLARIS,
    SHADOW,
    SHIPPER,
    VAULTLINE,
    build_world,
)

TEXT = {
    "ko": {
        "banner": "통합 원장 샌드박스 — Project Agorá에서 영감을 받은 비공식 교육용 시뮬레이션\n"
        "(BIS·IIF·중앙은행과 무관하며, 모든 통화·은행·기업은 가상입니다)",
        "s1": "1. 가상 세계: 세 나라, 세 통화, 하나의 원장",
        "s1_note": "중앙은행은 지준 토큰을, 은행은 예금 토큰을 발행합니다. 이층 구조는 그대로입니다.",
        "sheet": "{bank}의 대차대조표: 지준(자산) {res} / 예금(부채) {dep}",
        "s2": "2. 원자적 국경 간 지급 (일요일 밤에도 결제)",
        "s2_note": "Firefly Optics(루마리아)가 Moonmoss Textiles(님바라)에 120,000 LUMA를 보냅니다. 네 단계가 한 거래로 묶입니다:",
        "settled": "결제 완료: {tx}, 시각 {at} (결제 마감 시간 없음)",
        "received": "Moonmoss가 받은 금액: {amt}",
        "s3": "3. 매개 통화(vehicle currency) 경로",
        "s3_note": "LUMA→NIMB 직거래 호가가 사라지면 ORRA를 거쳐 갑니다. 그래도 여전히 한 거래입니다:",
        "s4": "4. PvP 외환 거래: 동시에 주고받기",
        "s4_note": "Polaris와 Vaultline이 지준을 맞바꿉니다. 한쪽만 지급되는 위험(Herstatt 위험)이 없습니다.",
        "s5": "5. 사전 검증: 실패하면 아무것도 움직이지 않음",
        "s5_note": "KYC가 끝나지 않은 Driftwood Traders에 보내려 합니다.",
        "rejected": "통합 원장: 결제 전에 거절됨 → {why}",
        "unchanged": "Firefly 잔액 변화 없음: {before} → {after}",
        "legacy": "비교용 기존 방식(단계별 결제): {done}/{total}단계까지 진행 후 실패, {hours:.0f}시간 경과",
        "stuck": "  중간에 멈춘 자금: {legs}",
        "sanction": "제재 대상 Shadow Shell Co.에 보내기 → {why}",
        "s6": "6. 프로그래머블 지급: 조건부 결제",
        "s6_note": "물품 도착이 확인되면 결제되는 계약입니다. 지금은 Firefly의 50,000 LUMA가 잠깁니다.",
        "locked": "잠긴 상태: 사용 가능 잔액 {avail} (잠금 {held})",
        "event": "운송사 Tidewater Logistics가 도착을 확인 → 계약 상태: {state}",
        "expire_note": "두 번째 계약은 기한까지 확인이 없어 자동으로 풀립니다.",
        "expired": "기한 경과 → 계약 상태: {state}, Firefly 사용 가능 잔액 {avail}",
        "s7": "7. 감사와 데이터 분리",
        "chain": "해시 체인 검증: {ok} (거래 {n}건)",
        "tamper": "과거 기록 하나를 고치면 검증: {ok}",
        "view": "{who}에게 보이는 거래 {n}건 (나머지 단계는 가려짐)",
        "invariants": "통화 보존 검사 통과: 모든 토큰의 발행량 = 잔액 합계",
        "done": "끝. 코드는 unified_ledger/ 폴더, 설명은 README.md에 있습니다.",
    },
    "en": {
        "banner": "Unified Ledger Sandbox — an unofficial educational simulation inspired by Project Agorá\n"
        "(not affiliated with the BIS, the IIF or any central bank; every currency, bank and firm is fictional)",
        "s1": "1. A fictional world: three countries, three currencies, one ledger",
        "s1_note": "Central banks issue reserve tokens, banks issue deposit tokens. The two-tier system stays.",
        "sheet": "{bank} balance sheet: reserves (assets) {res} / deposits owed {dep}",
        "s2": "2. An atomic cross-border payment (settling on a Sunday night)",
        "s2_note": "Firefly Optics (Lumaria) pays Moonmoss Textiles (Nimbara) 120,000 LUMA. Four steps, one transaction:",
        "settled": "Settled: {tx} at {at} (no cut-off times)",
        "received": "Moonmoss received {amt}",
        "s3": "3. Routing through a vehicle currency",
        "s3_note": "With no direct LUMA→NIMB quote, the payment goes through ORRA, still as one transaction:",
        "s4": "4. Payment versus payment (PvP) FX",
        "s4_note": "Polaris and Vaultline swap reserves. Neither can pay without being paid (no Herstatt risk).",
        "s5": "5. Pre-validation: if anything fails, nothing moves",
        "s5_note": "A payment to Driftwood Traders, whose KYC is not finished.",
        "rejected": "Unified ledger: rejected before settlement → {why}",
        "unchanged": "Firefly's balance is unchanged: {before} → {after}",
        "legacy": "Legacy comparison (step by step): failed after {done}/{total} steps, {hours:.0f} hours in",
        "stuck": "  money stuck part-way: {legs}",
        "sanction": "Paying the sanctioned Shadow Shell Co. → {why}",
        "s6": "6. Programmable payment: settle on a condition",
        "s6_note": "A contract pays when delivery is confirmed. Firefly's 50,000 LUMA is locked now.",
        "locked": "Locked: available {avail} (held {held})",
        "event": "The shipper, Tidewater Logistics, confirms delivery → contract state: {state}",
        "expire_note": "A second contract gets no confirmation before its deadline and unlocks by itself.",
        "expired": "Deadline passed → contract state: {state}, Firefly available {avail}",
        "s7": "7. Audit trail and data separation",
        "chain": "Hash chain verified: {ok} ({n} transactions)",
        "tamper": "After editing one past entry, verified: {ok}",
        "view": "{who} can see {n} transactions (other steps are redacted)",
        "invariants": "Conservation check passed: every token's supply equals the sum of its balances",
        "done": "Done. The code is in unified_ledger/, the explanation in README.md.",
    },
}


def run(lang: str = "ko", html_out: str | None = None) -> None:
    t = TEXT[lang]
    out = print

    def heading(key):
        out("\n" + t[key])
        out("-" * 60)

    world = build_world()
    L, quotes = world.ledger, world.quotes
    firefly_luma = L.deposit_asset(LANTERN, "LUMA")

    out("=" * 72)
    out(t["banner"])
    out("=" * 72)

    heading("s1")
    out(t["s1_note"])
    for bank in (LANTERN, KESTREL, POLARIS):
        sheet = L.balance_sheet(bank)
        res = ", ".join(L.currencies[c].format(v) for c, v in sorted(sheet["reserves"].items()))
        dep = ", ".join(
            L.currencies[c].format(v) for c, v in sorted(sheet["deposits_owed"].items()) if v
        ) or "0"
        out("  " + t["sheet"].format(bank=L.participant(bank).name, res=res, dep=dep))

    heading("s2")
    out(t["s2_note"])
    plan = plan_cross_border_payment(
        L, quotes, payer=FIREFLY, payer_bank=LANTERN, payee=MOONMOSS, payee_bank=KESTREL,
        amount=LUMA.to_minor(120_000), send_currency="LUMA", receive_currency="NIMB",
        memo="invoice LM-0042: optical glass",
    )
    for line in plan.describe(L):
        out("    " + line)
    entry = L.execute(plan.transaction)
    out("  " + t["settled"].format(tx=entry.tx_id, at=L.clock.now().strftime("%a %Y-%m-%d %H:%M UTC")))
    out("  " + t["received"].format(amt=NIMB.format(plan.received)))

    heading("s3")
    out(t["s3_note"])
    saved = list(quotes.quotes)
    quotes.quotes = [q for q in quotes.quotes if (q.sell, q.buy) != ("LUMA", "NIMB")]
    plan = plan_cross_border_payment(
        L, quotes, payer=FIREFLY, payer_bank=LANTERN, payee=MOONMOSS, payee_bank=KESTREL,
        amount=LUMA.to_minor(30_000), send_currency="LUMA", receive_currency="NIMB",
    )
    for line in plan.describe(L):
        out("    " + line)
    entry = L.execute(plan.transaction)
    out("  " + t["settled"].format(tx=entry.tx_id, at=L.clock.now().strftime("%a %Y-%m-%d %H:%M UTC")))
    quotes.quotes = saved

    heading("s4")
    out(t["s4_note"])
    pvp = plan_pvp(
        L, bank_a=POLARIS, currency_a="ORRA", amount_a=200_000_00,
        bank_b=VAULTLINE, currency_b="NIMB", amount_b=32_280_000,
    )
    entry = L.execute(pvp)
    for leg in pvp.legs:
        out(f"    {L.fmt(leg.asset, leg.amount):>20}  {leg.frm} -> {leg.to}")
    out("  " + t["settled"].format(tx=entry.tx_id, at=L.clock.now().strftime("%a %Y-%m-%d %H:%M UTC")))

    heading("s5")
    out(t["s5_note"])
    before = L.balance(firefly_luma, FIREFLY)
    plan = plan_cross_border_payment(
        L, quotes, payer=FIREFLY, payer_bank=LANTERN, payee=DRIFTWOOD, payee_bank=KESTREL,
        amount=LUMA.to_minor(10_000), send_currency="LUMA", receive_currency="NIMB",
    )
    try:
        L.execute(plan.transaction)
    except LedgerError as exc:
        out("  " + t["rejected"].format(why=exc))
    after = L.balance(firefly_luma, FIREFLY)
    out("  " + t["unchanged"].format(before=LUMA.format(before), after=LUMA.format(after)))
    result = run_sequentially(L, plan.transaction)
    out("  " + t["legacy"].format(done=result.completed_steps, total=result.total_steps, hours=result.elapsed_hours))
    stuck = "; ".join(f"{type(leg).__name__} {L.fmt(leg.asset, leg.amount)}" for leg in result.stuck)
    out(t["stuck"].format(legs=stuck))
    plan = plan_cross_border_payment(
        L, quotes, payer=FIREFLY, payer_bank=LANTERN, payee=SHADOW, payee_bank=KESTREL,
        amount=LUMA.to_minor(5_000), send_currency="LUMA", receive_currency="NIMB",
    )
    try:
        L.execute(plan.transaction)
    except LedgerError as exc:
        out("  " + t["sanction"].format(why=exc))

    heading("s6")
    out(t["s6_note"])
    events = EventBoard()
    terms = dict(
        payer=FIREFLY, payer_bank=LANTERN, payee=MOONMOSS, payee_bank=KESTREL,
        amount=LUMA.to_minor(50_000), send_currency="LUMA", receive_currency="NIMB",
        confirmer=SHIPPER, memo="pay on delivery",
    )
    first = ConditionalPayment.open(
        L, quotes, events, event="shipment-77:delivered",
        deadline=L.clock.now() + timedelta(days=10), **terms,
    )
    out("  " + t["locked"].format(
        avail=LUMA.format(L.available(firefly_luma, FIREFLY)),
        held=LUMA.format(L.held(firefly_luma, FIREFLY)),
    ))
    L.clock.advance(days=3)
    events.confirm("shipment-77:delivered", by=SHIPPER, at=L.clock.now())
    out("  " + t["event"].format(state=first.poke().value))
    out("  " + t["expire_note"])
    second = ConditionalPayment.open(
        L, quotes, events, event="shipment-78:delivered",
        deadline=L.clock.now() + timedelta(days=5), **terms,
    )
    L.clock.advance(days=6)
    out("  " + t["expired"].format(
        state=second.poke().value, avail=LUMA.format(L.available(firefly_luma, FIREFLY))
    ))

    heading("s7")
    out("  " + t["chain"].format(ok=L.verify_log(), n=len(L.log)))
    for who in (MOONMOSS, CB_NIMBARA):
        out("  " + t["view"].format(who=L.participant(who).name, n=len(L.view_for(who))))
    L.check_invariants()
    out("  " + t["invariants"])
    original = L.log[3]
    L.log[3] = original.__class__(**{**original.__dict__, "memo": "edited"})
    out("  " + t["tamper"].format(ok=L.verify_log()))
    L.log[3] = original
    if html_out:
        from .web_ui import write_dashboard

        path = write_dashboard(L, html_out)
        out(f"  Dashboard exported: {path}")
    out("\n" + t["done"])


def main(argv=None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lang", choices=sorted(TEXT), default="ko")
    parser.add_argument("--html", dest="html_out", default=None, help="Export interactive HTML audit dashboard")
    args = parser.parse_args(argv)
    run(args.lang, html_out=args.html_out)


if __name__ == "__main__":
    main()
