use super::*;
use crate::{
    domain::{Concurrency, Effort, Question, Submission},
    exam::{Report, Verdict},
    fingerprint::Fingerprint,
};
use dubias_offline::{AnalysisResult, Decision};
use serde_json::{from_value, json, to_value};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const NOW: u64 = 20000 * DAY;

fn config() -> Config {
    Config {
        name: "日常巡检".into(),
        spec: Spec {
            client_key_id: "key".into(),
            model: "model".into(),
            question: Question::Candy,
            effort: Effort::High,
            rp040: false,
        },
        scope: Scope::All {},
        schedule: Schedule::Interval { hours: 6 },
        daily_limit: 12,
        consecutive: 2,
        min_score: 80,
        offset_minutes: 480,
    }
}

fn accounts(ids: &[&str]) -> Vec<Account> {
    ids.iter()
        .map(|&id| Account {
            id: id.into(),
            name: format!("账号 {id}"),
        })
        .collect()
}

fn patrol(config: Config, ids: &[&str]) -> Ledger {
    let mut ledger = Ledger {
        sequence: 1,
        ..Ledger::default()
    };
    ledger
        .patrol
        .plans
        .push(Plan::new(1, 0, config, accounts(ids), NOW));
    ledger
}

fn start(ledger: &mut Ledger, ids: &[&str], now: u64) -> u64 {
    let batch = ledger
        .start_patrol(1, Ok(accounts(ids)), None, now)
        .unwrap();
    ledger.fill_patrol(now);
    batch
}

fn finish(ledger: &mut Ledger, status: Status, verdict: Option<Verdict>, at: u64) -> Health {
    let id = ledger.next_ready().unwrap().start().id;
    let mut job = ledger.take_active(id).unwrap();
    job.status = status;
    job.finished_at = Some(at);
    let mut report = Report::new(id);
    report.verdict = verdict;
    ledger.patrol.record(job, Some(&report));
    ledger.patrol.history[0].health
}

fn candy(correct: bool) -> Option<Verdict> {
    Some(Verdict::Candy {
        correct,
        answer: if correct { 21 } else { 22 },
    })
}

#[test]
fn next_tick_is_strict_local_and_merges_missed_periods() {
    let interval = Schedule::Interval { hours: 6 };
    assert_eq!(interval.next(NOW, 0, None), NOW + 6 * HOUR);
    assert_eq!(
        interval.next(NOW + DAY + 1, 480, Some(NOW)),
        NOW + 30 * HOUR
    );
    let daily = Schedule::Daily { minute: 8 * 60 };
    assert_eq!(daily.next(NOW - 1, 480, None), NOW);
    assert_eq!(daily.next(NOW, 480, None), NOW + DAY);
    assert_eq!(daily.next(NOW, -330, None), NOW + 13 * HOUR + HOUR / 2);
    let monday = Schedule::Weekly {
        weekday: 1,
        minute: 30,
    };
    assert_eq!(monday.next(0, 0, None), 4 * DAY + HOUR / 2);
    assert_eq!(
        monday.next(4 * DAY + HOUR / 2, 0, None),
        11 * DAY + HOUR / 2
    );
    let friday = Schedule::Weekly {
        weekday: 5,
        minute: 5,
    };
    assert_eq!(
        friday.next(20 * HOUR, 480, None),
        7 * DAY + 16 * HOUR + 300_000
    );
}

#[test]
fn config_is_closed_and_explicit_and_old_ledgers_default_to_off() {
    let mut old = to_value(Ledger::default()).unwrap();
    old.as_object_mut().unwrap().remove("patrol");
    let restored: Ledger = from_value(old).unwrap();
    assert!(!restored.patrol.busy() && restored.patrol.next_at().is_none());
    for (key, value) in [
        ("name", json!("  ")),
        ("name", json!("a".repeat(41))),
        ("schedule", json!({"kind":"weekly","minute":1,"weekday":8})),
        ("schedule", json!({"kind":"interval","hours":0})),
        ("schedule", json!({"kind":"daily","minute":1440})),
        ("scope", json!({"kind":"selected","accountIds":["1","1"]})),
        ("scope", json!({"kind":"selected","accountIds":[]})),
        ("scope", json!({"kind":"all","accountIds":["1"]})),
        ("offsetMinutes", json!(841)),
        ("consecutive", json!(0)),
        ("dailyLimit", json!(0)),
        ("dailyLimit", json!(10001)),
        ("minScore", json!(101)),
        ("enabled", json!(true)),
    ] {
        let mut data = to_value(config()).unwrap();
        data[key] = value;
        if let Ok(cfg) = from_value::<Config>(data) {
            assert!(cfg.validate().is_err(), "字段 {key}");
        }
    }
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    cfg.daily_limit = 2;
    assert!(cfg.validate().is_err());
}

#[test]
fn schedules_do_not_overlap_and_pause_only_affects_future_rounds() {
    let mut l = patrol(config(), &["a"]);
    assert_eq!(l.patrol.next_at(), None);
    l.patrol.plans[0].set_enabled(true, NOW);
    let first = NOW + 6 * HOUR;
    assert_eq!(l.patrol.next_at(), Some(first));
    start(&mut l, &["a"], first);
    assert!(
        l.start_patrol(1, Ok(accounts(&["a"])), None, first)
            .is_err()
    );
    assert_eq!(l.patrol.next_at(), Some(first + 6 * HOUR));
    l.patrol.plans[0].advance(first + 14 * HOUR);
    assert_eq!(l.patrol.next_at(), Some(first + 18 * HOUR));
    l.patrol.plans[0].set_enabled(false, first);
    assert!(l.patrol.busy());
    finish(&mut l, Status::Completed, candy(true), first + 20);
    assert!(!l.patrol.busy());
    assert_eq!(l.patrol.next_at(), None);
}

#[test]
fn manual_jobs_precede_remaining_patrol_without_occupying_waiting_accounts() {
    let mut l = patrol(config(), &["a", "b", "c"]);
    let batch = start(&mut l, &["a", "b", "c"], NOW);
    assert_eq!(l.pending.len(), 1);
    let id = l.next_ready().unwrap().start().id;
    assert_eq!(l.pending[0].batch, batch);
    assert!(l.preferences.is_none());
    assert!(l.check_available(&["a".into()]).is_err());
    assert!(l.check_available(&["b".into()]).is_ok());
    let manual = Submission {
        nonce: "manual-1".into(),
        spec: config().spec,
        account_ids: vec!["b".into()],
    };
    l.enqueue(manual, accounts(&["b"])).unwrap();
    l.apply(Action::SetConcurrency {
        concurrency: Concurrency::try_from(3).unwrap(),
    });
    l.fill_patrol(NOW);
    assert_eq!(l.next_ready().unwrap().start().account.id, "b");
    assert_eq!(l.next_ready().unwrap().start().account.id, "c");
    assert!(l.next_ready().is_none());
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().occupied, 1);
    assert_eq!(l.patrol.plans[0].used, 2);
    assert_eq!(l.apply(Action::CancelBatch { batch }).len(), 2);
    assert_eq!(l.pending[0].id, id);
    assert_eq!(l.pending[1].status, Status::Running);
    assert_eq!(l.receipts.len(), 1);
}

#[test]
fn quota_reserves_full_fingerprints_and_rotates_after_midnight() {
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    cfg.daily_limit = 5;
    let mut l = patrol(cfg, &["a", "b", "c"]);
    let ids = ["a", "b", "c"];
    start(&mut l, &ids, NOW);
    assert_eq!(l.pending[0].account.id, "a");
    finish(&mut l, Status::Failed, None, NOW + 1);
    l.fill_patrol(NOW + 1);
    assert!(!l.patrol.busy());
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().limited, 2);
    let midnight = l.patrol.plans[0].next_midnight(NOW);
    assert_eq!(midnight, NOW + 16 * HOUR);
    assert_eq!(l.patrol.plans[0].used_today(midnight - 1), 3);
    assert_eq!(l.patrol.plans[0].used_today(midnight), 0);
    start(&mut l, &ids, midnight);
    assert_eq!(l.pending[0].account.id, "b");
    let plan = &mut l.patrol.plans[0];
    assert!(plan.reserve_after_midnight(midnight));
    assert!(plan.reserve_after_midnight(midnight));
    assert!(!plan.reserve_after_midnight(midnight));
    assert_eq!(plan.used_today(midnight), 5);
}

#[test]
fn stopping_a_round_discards_backlog_and_does_not_affect_another_plan() {
    let mut l = patrol(config(), &["a", "b"]);
    l.patrol
        .plans
        .push(Plan::new(2, 1, config(), accounts(&["c"]), NOW));
    let batch = start(&mut l, &["a", "b"], NOW);
    l.start_patrol(2, Ok(accounts(&["c"])), None, NOW).unwrap();
    l.apply(Action::Pause);
    l.apply(Action::CancelBatch { batch });
    assert!(!l.patrol.plans[0].busy());
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().cancelled, 2);
    assert!(l.patrol.plans[1].busy());
    assert!(l.paused);
    l.apply(Action::Resume);
    l.fill_patrol(NOW);
    assert_eq!(l.pending[0].account.id, "c");
    l.apply(Action::CancelAll { revision: 0 });
    assert!(!l.patrol.busy() && l.pending.is_empty() && l.history.is_empty());
    assert_eq!(l.patrol.history.len(), 2);
}

#[test]
fn interrupted_patrol_does_not_repeat_or_evict_manual_history() {
    let mut l = patrol(config(), &["a"]);
    start(&mut l, &["a"], NOW);
    let job = l.next_ready().unwrap().start();
    for i in 0..HISTORY {
        let mut manual = job.clone();
        manual.patrol_id = None;
        manual.id = 100 + i as u64;
        l.archive(manual);
    }
    assert!(l.interrupt());
    l.fill_patrol(NOW);
    assert!(l.pending.is_empty() && !l.patrol.busy());
    assert_eq!(l.patrol.plans[0].used, 1);
    assert_eq!(l.history.len(), HISTORY);
    assert_eq!(l.history.back().unwrap().id, 100);
    assert_eq!(l.patrol.history[0].health, Health::Interrupted);
    assert!(l.patrol.plans[0].members[0].recent.is_empty());
}

#[test]
fn alarms_are_per_plan_and_recovery_needs_a_passing_result() {
    let mut l = patrol(config(), &["a"]);
    for (index, (status, verdict, expected)) in [
        (Status::Completed, candy(false), Health::Watch),
        (Status::Completed, candy(false), Health::Degraded),
        (Status::Completed, None, Health::Review),
        (Status::Completed, candy(true), Health::Recovered),
        (Status::Completed, candy(true), Health::Normal),
        (Status::Failed, None, Health::RequestError),
        (Status::Cancelled, None, Health::Cancelled),
        (Status::Completed, candy(true), Health::Recovered),
    ]
    .into_iter()
    .enumerate()
    {
        start(&mut l, &["a"], NOW + index as u64);
        assert_eq!(
            finish(&mut l, status, verdict, NOW + index as u64),
            expected
        );
    }
    assert_eq!(l.patrol.plans[0].members[0].recent.len(), 5);
    let mut cfg = config();
    cfg.spec.model = "other".into();
    l.patrol.plans[0].edit(cfg, accounts(&["a"]), NOW + 60);
    assert!(l.patrol.plans[0].members[0].recent.is_empty());
    assert_eq!(l.patrol.plans[0].used, 8);
    assert_eq!(l.patrol.history.len(), 8);
}

fn fingerprint(model: &str, probability: f64) -> Report {
    let mut report = Report::new(1);
    report.verdict = Some(Verdict::Fingerprint);
    report.fingerprint = Some(Fingerprint {
        decision: Decision::Scored,
        results: vec![AnalysisResult {
            model: model.into(),
            display_name: model.into(),
            family: String::new(),
            family_name: String::new(),
            score: 1.0,
            probability: Some(probability),
        }],
        counts: Vec::new(),
        used: 3,
        built_at: String::new(),
    });
    report
}

fn record_fingerprint(ledger: &mut Ledger, at: u64, model: &str, probability: f64) {
    start(ledger, &["a"], at);
    finish_fingerprint(ledger, at, model, probability);
}

fn finish_fingerprint(ledger: &mut Ledger, at: u64, model: &str, probability: f64) {
    let id = ledger.next_ready().unwrap().start().id;
    let mut job = ledger.take_active(id).unwrap();
    job.status = Status::Completed;
    job.finished_at = Some(at);
    let mut report = fingerprint(model, probability);
    report.id = id;
    report.summarize(&mut job, true);
    ledger.patrol.record(job, Some(&report));
}

#[test]
fn lower_gpt_fingerprint_alerts_immediately_without_becoming_the_baseline() {
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    cfg.spec.model = "gpt-6.3-astra".into();
    cfg.consecutive = 10;
    cfg.daily_limit = 30;
    let mut ledger = patrol(cfg, &["a"]);
    for (index, (model, prob, expected)) in [
        ("gpt-5.6-luna", 0.79, Health::Review),
        ("gpt-5.6-luna", 0.80, Health::Degraded),
        ("gpt-5.6-luna", 0.99, Health::Degraded),
        ("gpt-6.3-astra", 0.99, Health::Recovered),
        ("gpt-6.2-astra", 0.99, Health::Degraded),
        ("gpt-6.3-astra", 0.99, Health::Recovered),
        ("gpt-6.3-astra", 0.99, Health::Normal),
    ]
    .into_iter()
    .enumerate()
    {
        record_fingerprint(&mut ledger, NOW + index as u64, model, prob);
        let plan = &ledger.patrol.plans[0];
        assert_eq!(ledger.patrol.history[0].health, expected);
        assert_eq!(
            plan.last.as_ref().unwrap().alarms,
            usize::from(expected.alarm())
        );
        let member = &plan.members[0];
        assert_eq!(member.recent[0], expected);
        assert_eq!(
            member.baseline.as_deref(),
            (index >= 3).then_some("gpt-6.3-astra")
        );
    }
}

#[test]
fn legacy_lower_baseline_is_repaired_once_in_history_badges_and_run() {
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    cfg.spec.model = "gpt-5.6-luna".into();
    let mut ledger = patrol(cfg, &["a"]);
    record_fingerprint(&mut ledger, NOW, "gpt-5.6-luna", 0.99);
    record_fingerprint(&mut ledger, NOW + 1, "gpt-5.6-luna", 0.75);
    record_fingerprint(&mut ledger, NOW + 2, "gpt-5.6-luna", 0.98);

    // 模拟旧版请求 Astra 却将 Luna 记为正常基准。最早一条属于先前的 Luna 配置。
    let patrol = &mut ledger.patrol;
    let plan = &mut patrol.plans[0];
    plan.config.spec.model = "gpt-6.3-astra".into();
    Arc::make_mut(&mut plan.members)[0].recent.pop_back();
    for entry in patrol.history.iter_mut().take(2) {
        entry.job.spec = plan.config.spec.clone();
    }
    plan.dirty = false;
    patrol.history_dirty = false;
    assert!(patrol.repair_fingerprint_baselines());
    assert!(!patrol.repair_fingerprint_baselines());
    let plan = &patrol.plans[0];
    assert!(plan.dirty && patrol.history_dirty);
    assert_eq!(plan.last.as_ref().unwrap().alarms, 1);
    assert_eq!(plan.used, 9);
    assert_eq!(patrol.history[0].health, Health::Degraded);
    assert_eq!(patrol.history[1].health, Health::Review);
    assert_eq!(patrol.history[2].health, Health::Normal);
    assert_eq!(plan.members[0].baseline, None);
    assert_eq!(plan.members[0].recent, [Health::Degraded, Health::Review]);
    let view = crate::views::Views::default().publish(&ledger, 1);
    assert_eq!(view.patrol.badges["a"].health, Some(Health::Degraded));
    assert_eq!(view.patrol.stats.alarms, 1);
    record_fingerprint(&mut ledger, NOW + 3, "gpt-6.3-astra", 0.99);
    assert_eq!(ledger.patrol.history[0].health, Health::Recovered);
}

#[test]
fn baseline_repair_counts_only_the_last_run_even_when_history_has_wrapped() {
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    cfg.spec.model = "gpt-5.6-luna".into();
    cfg.daily_limit = 3 * (HISTORY + 2);
    let ids: Vec<_> = (0..HISTORY + 2).map(|i| i.to_string()).collect();
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let mut ledger = patrol(cfg, &ids);
    ledger
        .start_patrol(1, Ok(accounts(&ids)), Some(ids[0]), NOW)
        .unwrap();
    ledger.fill_patrol(NOW);
    finish_fingerprint(&mut ledger, NOW, "gpt-5.6-luna", 0.99);
    // 第二轮只够测其余 101 个账号，第一轮的结果和第二轮首条都已被挤出历史。
    start(&mut ledger, &ids, NOW + 1);
    while !ledger.pending.is_empty() {
        finish_fingerprint(&mut ledger, NOW + 1, "gpt-5.6-luna", 0.99);
        ledger.fill_patrol(NOW + 1);
    }
    let patrol = &mut ledger.patrol;
    let plan = &mut patrol.plans[0];
    plan.config.spec.model = "gpt-6.3-astra".into();
    for entry in &mut patrol.history {
        entry.job.spec = plan.config.spec.clone();
    }
    assert!(patrol.repair_fingerprint_baselines());
    let plan = &patrol.plans[0];
    assert_eq!(plan.last.as_ref().unwrap().alarms, HISTORY + 1);
    assert!(plan.members.iter().all(|m| m.recent[0] == Health::Degraded));
    assert!(patrol.history.iter().all(|e| e.health == Health::Degraded));
}

#[test]
fn fingerprint_downgrade_compares_numeric_gpt_versions_only() {
    for (requested, inferred, expected) in [
        ("gpt-6.10-astra", "gpt-6.3-astra", Health::Degraded),
        ("gpt-6.3-astra", "gpt-6.10-astra", Health::Normal),
        ("gpt-6.3-astra", "gpt-6-luna", Health::Degraded),
        ("gpt-6.2-astra", "gpt-6.2-sol", Health::Normal),
        ("gpt-6.3-astra", "claude-opus-5", Health::Normal),
        ("custom-alias", "gpt-5.6-luna", Health::Normal),
    ] {
        let mut cfg = config();
        cfg.spec.question = Question::Fingerprint;
        cfg.spec.model = requested.into();
        let mut ledger = patrol(cfg, &["a"]);
        record_fingerprint(&mut ledger, NOW, inferred, 0.99);
        assert_eq!(
            ledger.patrol.history[0].health, expected,
            "{requested} / {inferred}"
        );
    }
}

#[test]
fn fingerprint_change_requires_repeated_same_confident_model() {
    let mut cfg = config();
    cfg.spec.question = Question::Fingerprint;
    let account = accounts(&["a"]).pop().unwrap();
    let mut job = Job::queued(1, 1, account.clone(), cfg.spec.clone(), NOW);
    job.status = Status::Completed;
    let mut member = Member::new(account);
    for (model, prob, expected) in [
        ("a", 0.75, Health::Review),
        ("b", 0.95, Health::Normal),
        ("a", 0.85, Health::Watch),
        ("c", 0.85, Health::Watch),
        ("c", 0.85, Health::ModelChanged),
        ("b", 0.85, Health::Recovered),
    ] {
        let report = fingerprint(model, prob);
        assert_eq!(member.observe(&cfg, &job, Some(&report)), expected);
    }
    assert_eq!(member.baseline.as_deref(), Some("b"));
}

#[test]
fn dynamic_targets_and_fixed_targets_recheck_permissions_and_keep_only_their_scope() {
    let mut l = patrol(config(), &["a"]);
    start(&mut l, &["b", "c"], NOW);
    assert_eq!(l.patrol.plans[0].count, 2);
    assert_eq!(l.pending[0].account.id, "b");
    l.apply(Action::CancelAll { revision: 0 });
    let mut cfg = config();
    cfg.scope = Scope::Selected {
        account_ids: vec!["a".into(), "b".into()],
    };
    l.patrol.plans[0].edit(cfg, accounts(&["a", "b"]), NOW);
    start(&mut l, &["b"], NOW);
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().unavailable, 1);
    assert_eq!(l.pending[0].account.id, "b");
    assert_eq!(l.patrol.plans[0].members[0].account.name, "账号 a");
    finish(&mut l, Status::Completed, candy(true), NOW);
    assert!(
        l.start_patrol(1, Ok(accounts(&["c"])), Some("c"), NOW)
            .is_err()
    );
    l.start_patrol(1, Ok(accounts(&["a"])), Some("a"), NOW)
        .unwrap();
    l.fill_patrol(NOW);
    assert_eq!(l.pending[0].account.id, "a");
    assert_eq!(l.patrol.plans[0].count, 2);
    assert_eq!(l.patrol.plans[0].members[1].recent[0], Health::Normal);
}

#[test]
fn single_slot_manual_takeover_is_final_and_does_not_reserve_quota() {
    let mut l = patrol(config(), &["a", "b"]);
    start(&mut l, &["a", "b"], NOW);
    let active = l.next_ready().unwrap().start();
    l.enqueue(
        Submission {
            nonce: "takeover".into(),
            spec: config().spec,
            account_ids: vec!["b".into()],
        },
        accounts(&["b"]),
    )
    .unwrap();
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().occupied, 1);
    let mut job = l.take_active(active.id).unwrap();
    job.status = Status::Completed;
    job.finished_at = Some(NOW + 1);
    l.patrol.record(job, None);
    let manual = l.next_ready().unwrap().start();
    assert!(manual.patrol_id.is_none());
    l.take_active(manual.id).unwrap();
    l.fill_patrol(NOW + 2);
    assert_eq!(l.patrol.plans[0].used, 1);
    assert!(!l.patrol.busy() && l.pending.is_empty());
}

#[test]
fn pause_and_resume_with_only_waiting_patrol_accounts() {
    let mut l = patrol(config(), &["a", "b"]);
    start(&mut l, &["a", "b"], NOW);
    let id = l.next_ready().unwrap().start().id;
    l.apply(Action::Pause);
    let mut job = l.take_active(id).unwrap();
    job.status = Status::Completed;
    l.patrol.record(job, None);
    l.fill_patrol(NOW + 1);
    assert!(l.paused && l.pending.is_empty() && l.patrol.busy());
    l.apply(Action::Resume);
    l.fill_patrol(NOW + 2);
    assert_eq!(l.next_ready().unwrap().account.id, "b");
}

#[test]
fn exhausted_round_does_not_spill_over_to_the_next_day() {
    let mut cfg = config();
    cfg.daily_limit = 1;
    let mut l = patrol(cfg, &["a", "b"]);
    start(&mut l, &["a", "b"], NOW);
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().limited, 1);
    finish(&mut l, Status::Completed, candy(true), NOW + DAY);
    l.fill_patrol(NOW + DAY);
    assert!(l.pending.is_empty() && !l.patrol.busy());
    assert_eq!(l.patrol.plans[0].used_today(NOW + DAY), 0);
}

#[test]
fn overlapping_plans_do_not_issue_two_requests_for_the_same_waiting_account() {
    let mut l = patrol(config(), &["a", "b"]);
    start(&mut l, &["a", "b"], NOW);
    l.patrol
        .plans
        .push(Plan::new(10, 1, config(), accounts(&["a", "b", "c"]), NOW));
    l.start_patrol(10, Ok(accounts(&["a", "b", "c"])), None, NOW)
        .unwrap();
    finish(&mut l, Status::Completed, candy(true), NOW + 1);
    l.fill_patrol(NOW + 1);
    assert_eq!(l.pending[0].patrol_id, Some(10));
    assert_eq!(l.pending[0].account.id, "b");
    assert!(!l.patrol.plans[0].busy());
    for p in &l.patrol.plans {
        assert_eq!(p.last.as_ref().unwrap().occupied, 1);
    }
    finish(&mut l, Status::Completed, candy(true), NOW + 2);
    l.fill_patrol(NOW + 2);
    assert_eq!(l.pending[0].account.id, "c");
}

#[test]
fn f1_threshold_is_exclusive_and_drawing_is_review_only() {
    let mut cfg = config();
    cfg.spec.question = Question::Pompeii;
    let mut l = patrol(cfg, &["a"]);
    for (score, expected) in [
        (79.99, Health::Watch),
        (80.0, Health::Normal),
        (0.0, Health::Watch),
        (73.0, Health::LowScore),
        (80.0, Health::Recovered),
    ] {
        start(&mut l, &["a"], NOW);
        let verdict = Verdict::Pompeii {
            score,
            correct: vec![],
            extra: vec![],
            missing: vec![],
            ignored: vec![],
        };
        assert_eq!(
            finish(&mut l, Status::Completed, Some(verdict), NOW),
            expected
        );
    }
    let mut cfg = config();
    cfg.spec.question = Question::Pelican;
    l.patrol.plans[0].edit(cfg, accounts(&["a"]), NOW);
    start(&mut l, &["a"], NOW);
    assert_eq!(
        finish(&mut l, Status::Completed, Some(Verdict::Pelican), NOW),
        Health::Review
    );
    assert_eq!(l.patrol.plans[0].last.as_ref().unwrap().alarms, 0);
}

#[test]
fn history_and_rosters_are_bounded_independently_of_plan_size() {
    let mut cfg = config();
    cfg.name = "巡".repeat(40);
    cfg.daily_limit = MAX_DAILY;
    cfg.spec.model = "x".repeat(160);
    cfg.spec.client_key_id = "k".repeat(160);
    let ids = (0..MAX_MEMBERS)
        .map(|i| format!("{i:0160}"))
        .collect::<Vec<_>>();
    let ids = ids.iter().map(String::as_str).collect::<Vec<_>>();
    let mut l = patrol(cfg, &ids);
    start(&mut l, &ids, NOW);
    for i in 0..HISTORY + 1 {
        l.pending[0].summary = "模拟测评摘要".repeat(6);
        finish(&mut l, Status::Completed, candy(true), NOW + i as u64);
        l.fill_patrol(NOW + i as u64);
    }
    assert_eq!(l.patrol.history.len(), HISTORY);
    assert_eq!(l.patrol.history.back().unwrap().job.account.id, ids[1]);
    let members = &l.patrol.plans[0].members;
    assert_eq!(members[0].recent[0], Health::Normal);
    assert!(serde_json::to_vec(&l.patrol.history).unwrap().len() < 256 * 1024);
    assert!(serde_json::to_vec(&members[..100]).unwrap().len() < 256 * 1024);
    assert!(serde_json::to_vec(&members).unwrap().len() < 1024 * 1024);
}

#[test]
fn snapshots_share_untouched_plans_and_badges_favor_alarms_across_plans() {
    let views = crate::views::Views::default();
    let mut ledger = patrol(config(), &["a", "b"]);
    ledger
        .patrol
        .plans
        .push(Plan::new(2, 1, config(), accounts(&["a"]), NOW));
    let first = &mut Arc::make_mut(&mut ledger.patrol.plans[0].members)[0];
    first.recent.push_front(Health::Degraded);
    first.last_at = Some(NOW);
    let second = &mut Arc::make_mut(&mut ledger.patrol.plans[1].members)[0];
    second.recent.push_front(Health::Normal);
    second.last_at = Some(NOW + 1);
    ledger.patrol.revision = 1;
    let before = views.publish(&ledger, 3);
    assert_eq!(before.patrol.stats.total, 2);
    assert_eq!(before.patrol.stats.alarms, 1);
    assert_eq!(before.patrol.stats.pending, 1);
    assert_eq!(before.patrol.badges["a"].plan_id, 1);

    Arc::make_mut(&mut ledger.patrol.plans[0].members)[0]
        .recent
        .push_front(Health::Recovered);
    ledger.patrol.revision += 1;
    let after = views.publish(&ledger, 4);
    assert_eq!(before.patrol.badges["a"].health, Some(Health::Degraded));
    assert_eq!(after.patrol.badges["a"].plan_id, 2);
    assert_eq!(after.patrol.stats.alarms, 0);
    assert_eq!(after.patrol.stats.normal, 1);
    assert_ne!(before.versions.badges, after.versions.badges);
    assert_ne!(before.versions.members, after.versions.members);
    assert_eq!(before.versions.history, after.versions.history);
    assert_eq!(
        before.versions.patrol_history,
        after.versions.patrol_history
    );
    let shared = |i: usize| {
        Arc::ptr_eq(
            &before.patrol.source.plans[i].members,
            &after.patrol.source.plans[i].members,
        )
    };
    assert!(!shared(0));
    assert!(shared(1));

    ledger.patrol.plans[1].enabled = true;
    ledger.patrol.revision += 1;
    let enabled = views.publish(&ledger, 5);
    assert_ne!(after.versions.plans, enabled.versions.plans);
    assert_eq!(after.versions.members, enabled.versions.members);
    assert_eq!(after.versions.badges, enabled.versions.badges);
}
