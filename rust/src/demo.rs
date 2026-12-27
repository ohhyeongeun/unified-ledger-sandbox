use std::collections::BTreeMap;
use std::io::Write;

use chrono::{DateTime, Duration, Utc};

use crate::contracts::{ConditionalPayment, ConditionalTerms, EventBoard};
use crate::crossborder::{plan_cross_border_payment, plan_pvp, CrossBorderParams};
use crate::ledger::Leg;
use crate::legacy::run_sequentially;
use crate::world::{
    build_world, luma, nimb, CB_NIMBARA, DRIFTWOOD, FIREFLY, KESTREL, LANTERN, MOONMOSS, POLARIS,
    SHADOW, SHIPPER, VAULTLINE,
};

struct Text {
    banner: &'static str,
    s1: &'static str,
    s1_note: &'static str,
    s2: &'static str,
    s2_note: &'static str,
    s3: &'static str,
    s3_note: &'static str,
    s4: &'static str,
    s4_note: &'static str,
    s5: &'static str,
    s5_note: &'static str,
    s6: &'static str,
    s6_note: &'static str,
    expire_note: &'static str,
    s7: &'static str,
    invariants: &'static str,
    done: &'static str,
    ko: bool,
}

const KO: Text = Text {
    banner: "통합 원장 샌드박스 — Project Agorá에서 영감을 받은 비공식 교육용 시뮬레이션\n(BIS·IIF·중앙은행과 무관하며, 모든 통화·은행·기업은 가상입니다)",
    s1: "1. 가상 세계: 세 나라, 세 통화, 하나의 원장",
    s1_note: "중앙은행은 지준 토큰을, 은행은 예금 토큰을 발행합니다. 이층 구조는 그대로입니다.",
    s2: "2. 원자적 국경 간 지급 (일요일 밤에도 결제)",
    s2_note: "Firefly Optics(루마리아)가 Moonmoss Textiles(님바라)에 120,000 LUMA를 보냅니다. 네 단계가 한 거래로 묶입니다:",
    s3: "3. 매개 통화(vehicle currency) 경로",
    s3_note: "LUMA→NIMB 직거래 호가가 사라지면 ORRA를 거쳐 갑니다. 그래도 여전히 한 거래입니다:",
    s4: "4. PvP 외환 거래: 동시에 주고받기",
    s4_note: "Polaris와 Vaultline이 지준을 맞바꿉니다. 한쪽만 지급되는 위험(Herstatt 위험)이 없습니다.",
    s5: "5. 사전 검증: 실패하면 아무것도 움직이지 않음",
    s5_note: "KYC가 끝나지 않은 Driftwood Traders에 보내려 합니다.",
    s6: "6. 프로그래머블 지급: 조건부 결제",
    s6_note: "물품 도착이 확인되면 결제되는 계약입니다. 지금은 Firefly의 50,000 LUMA가 잠깁니다.",
    expire_note: "두 번째 계약은 기한까지 확인이 없어 자동으로 풀립니다.",
    s7: "7. 감사와 데이터 분리",
    invariants: "통화 보존 검사 통과: 모든 토큰의 발행량 = 잔액 합계",
    done: "끝. 코드는 rust/src/ 폴더, 설명은 README.md에 있습니다.",
    ko: true,
};

const EN: Text = Text {
    banner: "Unified Ledger Sandbox — an unofficial educational simulation inspired by Project Agorá\n(not affiliated with the BIS, the IIF or any central bank; every currency, bank and firm is fictional)",
    s1: "1. A fictional world: three countries, three currencies, one ledger",
    s1_note: "Central banks issue reserve tokens, banks issue deposit tokens. The two-tier system stays.",
    s2: "2. An atomic cross-border payment (settling on a Sunday night)",
    s2_note: "Firefly Optics (Lumaria) pays Moonmoss Textiles (Nimbara) 120,000 LUMA. Four steps, one transaction:",
    s3: "3. Routing through a vehicle currency",
    s3_note: "With no direct LUMA→NIMB quote, the payment goes through ORRA, still as one transaction:",
    s4: "4. Payment versus payment (PvP) FX",
    s4_note: "Polaris and Vaultline swap reserves. Neither can pay without being paid (no Herstatt risk).",
    s5: "5. Pre-validation: if anything fails, nothing moves",
    s5_note: "A payment to Driftwood Traders, whose KYC is not finished.",
    s6: "6. Programmable payment: settle on a condition",
    s6_note: "A contract pays when delivery is confirmed. Firefly's 50,000 LUMA is locked now.",
    expire_note: "A second contract gets no confirmation before its deadline and unlocks by itself.",
    s7: "7. Audit trail and data separation",
    invariants: "Conservation check passed: every token's supply equals the sum of its balances",
    done: "Done. The code is in rust/src/, the explanation in README.md.",
    ko: false,
};

pub fn run_to_writer<W: Write>(lang: &str, out: &mut W) -> std::io::Result<()> {
    let t = if lang == "en" { &EN } else { &KO };

    let heading = |title: &str, out: &mut W| -> std::io::Result<()> {
        writeln!(out, "\n{title}")?;
        writeln!(out, "{}", "-".repeat(60))
    };

    let mut world = build_world(None);
    let cur_luma = luma();
    let cur_nimb = nimb();
    let firefly_luma = world.ledger.deposit_asset(LANTERN, "LUMA").unwrap();

    writeln!(out, "{}", "=".repeat(72))?;
    writeln!(out, "{}", t.banner)?;
    writeln!(out, "{}", "=".repeat(72))?;

    // Scene 1
    heading(t.s1, out)?;
    writeln!(out, "{}", t.s1_note)?;
    for bank in [LANTERN, KESTREL, POLARIS] {
        let sheet = world.ledger.balance_sheet(bank);
        let res = sheet
            .reserves
            .iter()
            .map(|(c, &v)| world.ledger.currencies[c].format(v))
            .collect::<Vec<_>>()
            .join(", ");
        let dep_vec: Vec<String> = sheet
            .deposits_owed
            .iter()
            .filter(|(_, &v)| v != 0)
            .map(|(c, &v)| world.ledger.currencies[c].format(v))
            .collect();
        let dep = if dep_vec.is_empty() {
            "0".to_string()
        } else {
            dep_vec.join(", ")
        };
        let bank_name = &world.ledger.participant(bank).unwrap().name;
        if t.ko {
            writeln!(
                out,
                "  {bank_name}의 대차대조표: 지준(자산) {res} / 예금(부채) {dep}"
            )?;
        } else {
            writeln!(
                out,
                "  {bank_name} balance sheet: reserves (assets) {res} / deposits owed {dep}"
            )?;
        }
    }

    // Scene 2
    heading(t.s2, out)?;
    writeln!(out, "{}", t.s2_note)?;
    let plan = plan_cross_border_payment(
        &world.ledger,
        &world.quotes,
        CrossBorderParams::new(
            FIREFLY,
            LANTERN,
            MOONMOSS,
            KESTREL,
            cur_luma.to_minor_i64(120_000),
            "LUMA",
            "NIMB",
        )
        .with_memo("invoice LM-0042: optical glass"),
    )
    .unwrap();
    for line in plan.describe(&world.ledger) {
        writeln!(out, "    {line}")?;
    }
    let received = plan.received;
    let entry = world.ledger.execute(plan.transaction).unwrap();
    let at = world.ledger.clock.now().format("%a %Y-%m-%d %H:%M UTC");
    if t.ko {
        writeln!(
            out,
            "  결제 완료: {}, 시각 {} (결제 마감 시간 없음)",
            entry.tx_id, at
        )?;
        writeln!(out, "  Moonmoss가 받은 금액: {}", cur_nimb.format(received))?;
    } else {
        writeln!(
            out,
            "  Settled: {} at {} (no cut-off times)",
            entry.tx_id, at
        )?;
        writeln!(out, "  Moonmoss received {}", cur_nimb.format(received))?;
    }

    // Scene 3
    heading(t.s3, out)?;
    writeln!(out, "{}", t.s3_note)?;
    let saved = world.quotes.quotes.clone();
    world
        .quotes
        .quotes
        .retain(|q| !(q.sell == "LUMA" && q.buy == "NIMB"));
    let plan = plan_cross_border_payment(
        &world.ledger,
        &world.quotes,
        CrossBorderParams::new(
            FIREFLY,
            LANTERN,
            MOONMOSS,
            KESTREL,
            cur_luma.to_minor_i64(30_000),
            "LUMA",
            "NIMB",
        ),
    )
    .unwrap();
    for line in plan.describe(&world.ledger) {
        writeln!(out, "    {line}")?;
    }
    let entry = world.ledger.execute(plan.transaction).unwrap();
    let at = world.ledger.clock.now().format("%a %Y-%m-%d %H:%M UTC");
    if t.ko {
        writeln!(
            out,
            "  결제 완료: {}, 시각 {} (결제 마감 시간 없음)",
            entry.tx_id, at
        )?;
    } else {
        writeln!(
            out,
            "  Settled: {} at {} (no cut-off times)",
            entry.tx_id, at
        )?;
    }
    world.quotes.quotes = saved;

    // Scene 4
    heading(t.s4, out)?;
    writeln!(out, "{}", t.s4_note)?;
    let pvp = plan_pvp(
        &world.ledger,
        POLARIS,
        "ORRA",
        20_000_000,
        VAULTLINE,
        "NIMB",
        32_280_000,
        "",
    )
    .unwrap();
    let pvp_legs = pvp.legs.clone();
    let entry = world.ledger.execute(pvp).unwrap();
    for leg in &pvp_legs {
        if let Leg::Transfer {
            asset,
            frm,
            to,
            amount,
        } = leg
        {
            let formatted = world.ledger.fmt(asset, *amount).unwrap();
            writeln!(out, "    {formatted:>20}  {frm} -> {to}")?;
        }
    }
    let at = world.ledger.clock.now().format("%a %Y-%m-%d %H:%M UTC");
    if t.ko {
        writeln!(
            out,
            "  결제 완료: {}, 시각 {} (결제 마감 시간 없음)",
            entry.tx_id, at
        )?;
    } else {
        writeln!(
            out,
            "  Settled: {} at {} (no cut-off times)",
            entry.tx_id, at
        )?;
    }

    // Scene 5
    heading(t.s5, out)?;
    writeln!(out, "{}", t.s5_note)?;
    let before = world.ledger.balance(&firefly_luma, FIREFLY);
    let plan = plan_cross_border_payment(
        &world.ledger,
        &world.quotes,
        CrossBorderParams::new(
            FIREFLY,
            LANTERN,
            DRIFTWOOD,
            KESTREL,
            cur_luma.to_minor_i64(10_000),
            "LUMA",
            "NIMB",
        ),
    )
    .unwrap();
    if let Err(exc) = world.ledger.execute(plan.transaction.clone()) {
        if t.ko {
            writeln!(out, "  통합 원장: 결제 전에 거절됨 → {exc}")?;
        } else {
            writeln!(out, "  Unified ledger: rejected before settlement → {exc}")?;
        }
    }
    let after = world.ledger.balance(&firefly_luma, FIREFLY);
    if t.ko {
        writeln!(
            out,
            "  Firefly 잔액 변화 없음: {} → {}",
            cur_luma.format(before),
            cur_luma.format(after)
        )?;
    } else {
        writeln!(
            out,
            "  Firefly's balance is unchanged: {} → {}",
            cur_luma.format(before),
            cur_luma.format(after)
        )?;
    }
    let result = run_sequentially(&mut world.ledger, &plan.transaction, 6.0);
    if t.ko {
        writeln!(
            out,
            "  비교용 기존 방식(단계별 결제): {}/{}단계까지 진행 후 실패, {:.0}시간 경과",
            result.completed_steps, result.total_steps, result.elapsed_hours
        )?;
    } else {
        writeln!(
            out,
            "  Legacy comparison (step by step): failed after {}/{} steps, {:.0} hours in",
            result.completed_steps, result.total_steps, result.elapsed_hours
        )?;
    }
    let stuck = result
        .stuck
        .iter()
        .map(|leg| {
            format!(
                "{} {}",
                leg.type_name(),
                world.ledger.fmt(leg.asset_id(), leg.amount()).unwrap()
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    if t.ko {
        writeln!(out, "  중간에 멈춘 자금: {stuck}")?;
    } else {
        writeln!(out, "  money stuck part-way: {stuck}")?;
    }

    let plan = plan_cross_border_payment(
        &world.ledger,
        &world.quotes,
        CrossBorderParams::new(
            FIREFLY,
            LANTERN,
            SHADOW,
            KESTREL,
            cur_luma.to_minor_i64(5_000),
            "LUMA",
            "NIMB",
        ),
    )
    .unwrap();
    if let Err(exc) = world.ledger.execute(plan.transaction) {
        if t.ko {
            writeln!(out, "  제재 대상 Shadow Shell Co.에 보내기 → {exc}")?;
        } else {
            writeln!(out, "  Paying the sanctioned Shadow Shell Co. → {exc}")?;
        }
    }

    // Scene 6
    heading(t.s6, out)?;
    writeln!(out, "{}", t.s6_note)?;
    let mut events = EventBoard::new();
    let base_terms = |event: &str, now: DateTime<Utc>, days: i64| ConditionalTerms {
        payer: FIREFLY.to_string(),
        payer_bank: LANTERN.to_string(),
        payee: MOONMOSS.to_string(),
        payee_bank: KESTREL.to_string(),
        amount: cur_luma.to_minor_i64(50_000),
        send_currency: "LUMA".to_string(),
        receive_currency: "NIMB".to_string(),
        event: event.to_string(),
        confirmer: SHIPPER.to_string(),
        deadline: now + Duration::days(days),
        memo: "pay on delivery".to_string(),
        metadata: BTreeMap::new(),
    };

    let now1 = world.ledger.clock.now();
    let mut first = ConditionalPayment::open(
        &mut world.ledger,
        &world.quotes,
        base_terms("shipment-77:delivered", now1, 10),
    )
    .unwrap();
    let avail = cur_luma.format(world.ledger.available(&firefly_luma, FIREFLY));
    let held = cur_luma.format(world.ledger.held(&firefly_luma, FIREFLY, &[]));
    if t.ko {
        writeln!(out, "  잠긴 상태: 사용 가능 잔액 {avail} (잠금 {held})")?;
    } else {
        writeln!(out, "  Locked: available {avail} (held {held})")?;
    }
    world.ledger.clock.advance_days(3);
    events.confirm("shipment-77:delivered", SHIPPER, world.ledger.clock.now());
    let state = first
        .poke(&mut world.ledger, &world.quotes, &events)
        .unwrap();
    if t.ko {
        writeln!(
            out,
            "  운송사 Tidewater Logistics가 도착을 확인 → 계약 상태: {}",
            state.as_str()
        )?;
    } else {
        writeln!(
            out,
            "  The shipper, Tidewater Logistics, confirms delivery → contract state: {}",
            state.as_str()
        )?;
    }

    writeln!(out, "{}", t.expire_note)?;
    let now2 = world.ledger.clock.now();
    let mut second = ConditionalPayment::open(
        &mut world.ledger,
        &world.quotes,
        base_terms("shipment-78:delivered", now2, 5),
    )
    .unwrap();
    world.ledger.clock.advance_days(6);
    let state = second
        .poke(&mut world.ledger, &world.quotes, &events)
        .unwrap();
    let avail = cur_luma.format(world.ledger.available(&firefly_luma, FIREFLY));
    if t.ko {
        writeln!(
            out,
            "  기한 경과 → 계약 상태: {}, Firefly 사용 가능 잔액 {avail}",
            state.as_str()
        )?;
    } else {
        writeln!(
            out,
            "  Deadline passed → contract state: {}, Firefly available {avail}",
            state.as_str()
        )?;
    }

    // Scene 7
    heading(t.s7, out)?;
    let ok = world.ledger.verify_log();
    let n = world.ledger.log.len();
    if t.ko {
        writeln!(out, "  해시 체인 검증: {ok} (거래 {n}건)")?;
    } else {
        writeln!(out, "  Hash chain verified: {ok} ({n} transactions)")?;
    }
    for who in [MOONMOSS, CB_NIMBARA] {
        let who_name = &world.ledger.participant(who).unwrap().name;
        let vn = world.ledger.view_for(who).unwrap().len();
        if t.ko {
            writeln!(
                out,
                "  {who_name}에게 보이는 거래 {vn}건 (나머지 단계는 가려짐)"
            )?;
        } else {
            writeln!(
                out,
                "  {who_name} can see {vn} transactions (other steps are redacted)"
            )?;
        }
    }
    world.ledger.check_invariants().unwrap();
    writeln!(out, "  {}", t.invariants)?;

    let original = world.ledger.log[3].clone();
    world.ledger.log[3].memo = "edited".to_string();
    let tamper_ok = world.ledger.verify_log();
    if t.ko {
        writeln!(out, "  과거 기록 하나를 고치면 검증: {tamper_ok}")?;
    } else {
        writeln!(out, "  After editing one past entry, verified: {tamper_ok}")?;
    }
    world.ledger.log[3] = original;
    writeln!(out, "\n{}", t.done)?;
    Ok(())
}

pub fn run(lang: &str) {
    let mut stdout = std::io::stdout().lock();
    let _ = run_to_writer(lang, &mut stdout);
}
