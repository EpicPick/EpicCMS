//! A/B tests on content. An `experiment` block holds two variants of a section; visitors
//! are split between them and the results compared. The split and the state live outside
//! the document, so that they change without publishing it again.
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// Nested component holding the variants, in its `a` and `b` blocks fields.
pub const EXPERIMENT: &str = "experiment";

/// What visitors receive for a test.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Both variants; `share` percent of visitors see B.
    Split { share: i32, goal: String },
    /// A single variant: not started, paused, or a winner was chosen.
    Only(char),
}

fn is_experiment(v: &Value) -> bool {
    v.get("component").and_then(Value::as_str) == Some(EXPERIMENT)
}

/// Identity of a test: its block id, or the one of its source inside a shared block.
pub fn key_of(block: &Value) -> Option<Uuid> {
    block
        .pointer("/experiment/id")
        .or_else(|| block.get("id"))?
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
}

/// Remembers the identity of a test before its ids are replaced.
pub fn mark(block: &mut Value) {
    if is_experiment(block)
        && let Some(id) = key_of(block)
    {
        block["experiment"] = json!({ "id": id });
    }
}

/// Tests found anywhere in `fields`.
pub fn keys(fields: &Map<String, Value>) -> Vec<Uuid> {
    fn walk(v: &Value, out: &mut Vec<Uuid>) {
        if is_experiment(v)
            && let Some(id) = key_of(v)
            && !out.contains(&id)
        {
            out.push(id);
        }
        match v {
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    fields.values().for_each(|v| walk(v, &mut out));
    out
}

/// Whether a variant contains another test: results would be mixed.
pub fn nested(fields: &Map<String, Value>) -> bool {
    fn walk(v: &Value, inside: bool) -> bool {
        let here = is_experiment(v);
        if here && inside {
            return true;
        }
        match v {
            Value::Array(a) => a.iter().any(|x| walk(x, inside)),
            Value::Object(o) => o.values().any(|x| walk(x, inside || here)),
            _ => false,
        }
    }
    fields.values().any(|v| walk(v, false))
}

pub fn variant(block: &Value, which: char) -> Option<&Value> {
    block.get("fields")?.get(which.to_string())?.get(0)
}

/// Applies the plans: a running test keeps both variants with its settings, any other is
/// replaced by the single variant to show (A when the chosen one is missing).
pub fn resolve(fields: &mut Map<String, Value>, plan: &dyn Fn(Uuid) -> Plan) {
    fn walk(v: &mut Value, plan: &dyn Fn(Uuid) -> Plan) {
        match v {
            Value::Array(items) => {
                items.retain_mut(|item| {
                    if !is_experiment(item) {
                        walk(item, plan);
                        return true;
                    }
                    let Some(key) = key_of(item) else {
                        return false;
                    };
                    let complete = variant(item, 'a').is_some() && variant(item, 'b').is_some();
                    let shown = match plan(key) {
                        Plan::Split { share, goal } if complete && (1..100).contains(&share) => {
                            item["experiment"] = json!({"id": key, "share": share, "goal": goal});
                            return true;
                        }
                        Plan::Split { share, .. } if share >= 100 => 'b',
                        Plan::Split { .. } => 'a',
                        Plan::Only(w) => w,
                    };
                    let other = if shown == 'a' { 'b' } else { 'a' };
                    match variant(item, shown).or_else(|| variant(item, other)) {
                        Some(block) => {
                            *item = block.clone();
                            true
                        }
                        None => false,
                    }
                });
            }
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, plan)),
            _ => {}
        }
    }
    fields.values_mut().for_each(|v| walk(v, plan));
}

// ---------------------------------------------------------------- results

/// Visitors and results of one variant. `value` sums the amounts of orders, `value_sq`
/// their squares (needed for the spread).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Counts {
    pub views: f64,
    pub goals: f64,
    pub value: f64,
    pub value_sq: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Too early: the gap may come from chance.
    Collecting,
    A,
    B,
    /// Enough visitors, and no visible difference.
    Even,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    /// Results per visitor: conversion rate, or revenue for orders.
    pub a: f64,
    pub b: f64,
    /// Gain of B over A (0.12 = +12 %).
    pub lift: Option<f64>,
    /// Probability that the gap is not due to chance, 0 to 1.
    pub confidence: f64,
    pub verdict: Verdict,
    /// Visitors per variant to detect a gain of 20 %.
    pub needed: Option<u64>,
}

/// Results are looked at every day: a strict threshold and a minimum duration keep the
/// repeated looks from producing false winners.
const CONFIDENCE: f64 = 0.99;
const MIN_DAYS: i64 = 7;
const MIN_VIEWS: f64 = 100.0;
const MIN_GOALS: f64 = 25.0;

/// Compares the variants. Each stratum is a period with a constant split: comparing
/// inside periods, then combining, stays fair when the split was changed on the way.
pub fn analyse(strata: &[(Counts, Counts)], days: i64, revenue: bool) -> Analysis {
    let sum = |pick: fn(&(Counts, Counts)) -> &Counts| {
        strata
            .iter()
            .map(pick)
            .fold(Counts::default(), |t, c| Counts {
                views: t.views + c.views,
                goals: t.goals + c.goals,
                value: t.value + c.value,
                value_sq: t.value_sq + c.value_sq,
            })
    };
    let (a, b) = (sum(|s| &s.0), sum(|s| &s.1));
    let metric = |c: &Counts| {
        let total = if revenue { c.value } else { c.goals };
        if c.views > 0.0 { total / c.views } else { 0.0 }
    };
    let (mut weights, mut gap, mut spread) = (0.0, 0.0, 0.0);
    for (sa, sb) in strata {
        if sa.views < 1.0 || sb.views < 1.0 {
            continue;
        }
        let variance = if revenue {
            let own = |c: &Counts| (c.value_sq / c.views - metric(c).powi(2)).max(0.0) / c.views;
            own(sa) + own(sb)
        } else {
            let p = (sa.goals + sb.goals) / (sa.views + sb.views);
            p * (1.0 - p).max(0.0) * (1.0 / sa.views + 1.0 / sb.views)
        };
        let w = sa.views * sb.views / (sa.views + sb.views);
        weights += w;
        gap += w * (metric(sb) - metric(sa));
        spread += w * w * variance;
    }
    let confidence = if spread > 0.0 {
        (1.0 - 2.0 * (1.0 - normal(gap.abs() / spread.sqrt()))).clamp(0.0, 0.9999)
    } else {
        0.0
    };
    let gap = if weights > 0.0 { gap / weights } else { 0.0 };
    let rate = (a.goals + b.goals) / (a.views + b.views).max(1.0);
    let needed =
        (rate > 0.0 && rate < 1.0).then(|| (23.4 * (1.0 - rate) / (0.04 * rate)).ceil() as u64);
    let enough = days >= MIN_DAYS
        && a.views >= MIN_VIEWS
        && b.views >= MIN_VIEWS
        && a.goals + b.goals >= MIN_GOALS;
    let verdict = if !enough {
        Verdict::Collecting
    } else if confidence >= CONFIDENCE {
        if gap > 0.0 { Verdict::B } else { Verdict::A }
    } else if needed.is_some_and(|n| a.views.min(b.views) >= n as f64) {
        Verdict::Even
    } else {
        Verdict::Collecting
    };
    let base = metric(&a);
    Analysis {
        a: base,
        b: metric(&b),
        lift: (base > 0.0).then_some(gap / base),
        confidence,
        verdict,
        needed,
    }
}

/// Standard normal distribution (Abramowitz and Stegun 26.2.17, error below 1e-7).
fn normal(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * x);
    let poly = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    1.0 - (-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt() * poly
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(views: f64, goals: f64) -> Counts {
        Counts {
            views,
            goals,
            ..Default::default()
        }
    }

    fn page(id: Uuid) -> Map<String, Value> {
        let v = |t: &str| json!([{"id":Uuid::now_v7(),"component":"hero","fields":{"title":t}}]);
        Map::from_iter([(
            "body".to_string(),
            json!([{"id":id,"component":EXPERIMENT,"fields":{"a":v("A"),"b":v("B")}}]),
        )])
    }

    #[test]
    fn a_page_receives_both_variants_only_while_the_test_runs() {
        let id = Uuid::now_v7();
        assert_eq!(keys(&page(id)), vec![id]);
        let run = |p: Plan| {
            let mut f = page(id);
            resolve(&mut f, &|_| p.clone());
            f["body"][0].clone()
        };
        let split = |share| Plan::Split {
            share,
            goal: "click".into(),
        };
        assert_eq!(
            run(split(30))["experiment"],
            json!({"id":id,"share":30,"goal":"click"})
        );
        assert_eq!(run(split(0))["fields"]["title"], "A");
        assert_eq!(run(split(100))["fields"]["title"], "B");
        assert_eq!(run(Plan::Only('b'))["fields"]["title"], "B");
        let mut lone = page(id);
        lone["body"][0]["fields"]["b"] = json!([]);
        resolve(&mut lone, &|_| Plan::Only('b'));
        assert_eq!(lone["body"][0]["fields"]["title"], "A");
        let mut inside = page(id);
        assert!(!nested(&inside));
        inside["body"][0]["fields"]["a"] = page(Uuid::now_v7())["body"].clone();
        assert!(nested(&inside));
    }

    #[test]
    fn a_winner_needs_time_visitors_and_a_clear_gap() {
        let clear = [(counts(2000.0, 100.0), counts(2000.0, 160.0))];
        assert_eq!(analyse(&clear, 2, false).verdict, Verdict::Collecting);
        let r = analyse(&clear, 8, false);
        assert_eq!(r.verdict, Verdict::B);
        assert!((r.lift.unwrap() - 0.6).abs() < 1e-9 && r.confidence > 0.999);
        let thin = [(counts(2000.0, 100.0), counts(2000.0, 115.0))];
        assert_eq!(analyse(&thin, 30, false).verdict, Verdict::Collecting);
        let same = [(counts(40000.0, 2000.0), counts(40000.0, 2010.0))];
        assert_eq!(analyse(&same, 30, false).verdict, Verdict::Even);
        assert_eq!(analyse(&[], 30, false).verdict, Verdict::Collecting);
    }

    #[test]
    fn changing_the_split_does_not_invent_a_winner() {
        // both variants convert alike in each period, but B was mostly shown in the good one
        let periods = [
            (counts(9000.0, 90.0), counts(1000.0, 10.0)),
            (counts(1000.0, 100.0), counts(9000.0, 900.0)),
        ];
        let r = analyse(&periods, 30, false);
        assert!(r.b > 4.0 * r.a, "the raw totals are misleading");
        assert!(r.confidence < 0.01 && r.verdict != Verdict::B, "{r:?}");
    }

    #[test]
    fn revenue_can_contradict_the_number_of_orders() {
        let c = |goals: f64, each: f64| Counts {
            views: 5000.0,
            goals,
            value: goals * each,
            value_sq: goals * each * each,
        };
        let r = analyse(&[(c(300.0, 40.0), c(260.0, 90.0))], 14, true);
        assert_eq!(r.verdict, Verdict::B);
        assert!(r.b > r.a);
    }
}
