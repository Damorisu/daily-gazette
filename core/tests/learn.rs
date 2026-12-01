use gazette_core::{
    events::{Action, Event},
    item::{Item, Kind},
    rank::{
        self, Weights,
        learn::{self, Model},
    },
    text::{Analysis, trend},
    time::DAY,
};

fn item(i: usize, topic: &str, at: i64) -> Item {
    let mut it = Item::new(
        i.to_string(),
        Kind::News,
        format!("{topic} unique{i}"),
        format!("https://e.com/{i}"),
        "hn",
        at,
    );
    it.text = format!("{} shared{topic}", format!("{topic} ").repeat(1000));
    it.set_signal("hn.points", i as f64);
    it
}
fn event(i: usize, action: Action, at: i64) -> Event {
    Event {
        item_id: i.to_string(),
        action,
        at,
    }
}

#[test]
fn learns_topics_and_binary_features() {
    let items = vec![
        item(0, "agent", 0),
        item(1, "crypto", 0),
        item(2, "agent", 0),
        item(3, "crypto", 0),
    ];
    let a = Analysis::build(&items);
    let events = vec![
        event(0, Action::Open, 1),
        event(0, Action::Save, 2),
        event(1, Action::Hide, 3),
    ];
    let m = Model::train(&items, &a, &events);
    assert!(m.predict(&items, &a, 2) > m.predict(&items, &a, 3));
    let f = learn::features(&items[0], &a, 0);
    assert!(f.windows(2).all(|p| p[0] < p[1]));
    assert_eq!(m.alpha(), 3.0 / 200.0);
    assert_eq!(
        Model::train(&items, &a, &vec![event(0, Action::Open, 0); 250]).alpha(),
        1.0
    );
}

#[test]
fn labels_and_daily_impression_negatives() {
    for (action, expected) in [
        (Action::Open, Some((1.0, 1.0))),
        (Action::Save, Some((1.0, 3.0))),
        (Action::More, Some((1.0, 3.0))),
        (Action::Hide, Some((0.0, 3.0))),
        (Action::Less, Some((0.0, 3.0))),
        (Action::Impression, Some((0.0, 0.2))),
        (Action::Unsave, None),
        (Action::Unhide, None),
    ] {
        assert_eq!(learn::label(action), expected);
    }
    let items = vec![item(0, "agent", 0)];
    let a = Analysis::build(&items);
    let events = vec![
        event(0, Action::Impression, 1),
        event(0, Action::Open, 2),
        event(0, Action::Impression, DAY),
        event(0, Action::Impression, DAY + 1),
        event(99, Action::Save, 3),
        event(0, Action::Unsave, 4),
    ];
    let m = Model::train(&items, &a, &events);
    assert_eq!((m.updates, m.explicit), (2, 1));
    assert_eq!(Model::train(&items, &a, &[]).alpha(), 0.0);
}

#[test]
fn less_halves_score_and_three_hides_lower_topic_ranks() {
    let items: Vec<Item> = (0..18)
        .map(|i| item(i, if i < 9 { "crypto" } else { "agent" }, 0))
        .collect();
    let a = Analysis::build(&items);
    assert!(a.similarity(0, 1) >= 0.5);
    let m = Model::train(&items, &a, &[]);
    let run = |events: &[Event], model: &Model| {
        rank::personalized(
            &items,
            &a,
            &[],
            Weights::default(),
            10,
            18,
            |_| true,
            model,
            events,
        )
    };
    let before = run(&[], &m);
    let after = run(&[event(0, Action::Less, 1)], &m);
    let score = |list: &[rank::Ranked]| list.iter().find(|r| r.index == 1).unwrap().score;
    let original = before.iter().find(|r| r.index == 1).unwrap();
    let base = 0.5 * original.interest + 0.3 * original.popularity + 0.2 * original.freshness;
    let noise = score(&before) - base;
    assert!((score(&after) - (base * 0.5 + noise)).abs() < 1e-12);
    let events: Vec<Event> = (0..3)
        .map(|i| event(i, Action::Hide, 1 + i as i64))
        .collect();
    let model = Model::train(&items, &a, &events);
    let after = run(&events, &model);
    let mean = |list: &[rank::Ranked]| {
        let positions: Vec<usize> = list
            .iter()
            .enumerate()
            .filter(|(_, r)| (3..9).contains(&r.index))
            .map(|(p, _)| p + 1)
            .collect();
        positions.iter().sum::<usize>() as f64 / positions.len() as f64
    };
    assert!(mean(&after) > mean(&before));
}

#[test]
fn tenth_slot_explores_only_with_interest() {
    let items: Vec<Item> = (0..60)
        .map(|i| item(i, if i < 30 { "agent" } else { "crypto" }, 0))
        .collect();
    let a = Analysis::build(&items);
    let m = Model::train(&items, &a, &[]);
    let run = |keys: &[String]| {
        rank::personalized(
            &items,
            &a,
            keys,
            Weights::default(),
            1,
            50,
            |_| true,
            &m,
            &[],
        )
    };
    assert!(run(&[]).iter().all(|r| !r.exploration));
    let list = run(&["agent".into()]);
    assert!(list[9].exploration);
    assert!(list[19].exploration);
    assert!(list[29].exploration);
    assert!(!list[39].exploration);
    assert!(!list[49].exploration);
    assert!(list[9].interest < 0.5);
    let ids: std::collections::HashSet<_> = list.iter().map(|r| r.index).collect();
    assert_eq!(ids.len(), list.len());
}

#[test]
fn trends_count_documents_and_order_z_scores() {
    let now = 30 * DAY;
    let mut items: Vec<Item> = (0..4).map(|i| item(i, "agent", now - 1)).collect();
    items.extend((4..7).map(|i| item(i, "crypto", now - 2)));
    items.extend((7..21).map(|i| item(i, "agent", (i as i64 + 8) * DAY)));
    items.push(item(21, "crypto", now + 1));
    let a = Analysis::build(&items);
    let ts = trend::trending(&items, &a, now, 100);
    let agent = ts.iter().find(|t| t.term == "agent").unwrap();
    assert_eq!(agent.count, 4);
    assert!((agent.z - 3.0 / 2.0f64.sqrt()).abs() < 1e-12);
    assert_eq!(ts[0].z, 3.0);
    assert!(ts.windows(2).all(|p| p[0].z >= p[1].z));
}

#[test]
fn evaluation_is_bounded_and_requires_days() {
    let items = vec![item(0, "agent", 0), item(1, "crypto", 0)];
    let a = Analysis::build(&items);
    assert!(
        learn::evaluate(&items, &a, &[])
            .unwrap_err()
            .contains("부족")
    );
    let mut events = Vec::new();
    for day in 0..10 {
        events.extend([
            event(0, Action::Impression, day * DAY),
            event(1, Action::Impression, day * DAY),
            event(0, Action::Open, day * DAY + 1),
        ]);
    }
    let result = learn::evaluate(&items, &a, &events).unwrap();
    assert_eq!(result.len(), 3);
    for d in result {
        assert_eq!(d.precision, 0.5);
        assert!((0.0..=1.0).contains(&d.baseline));
    }
}

#[test]
fn immediate_rewards_expire_and_ignore_future_events() {
    let items = vec![item(0, "agent", 0), item(1, "agent", 0)];
    let a = Analysis::build(&items);
    let model = Model::train(&items, &a, &[]);
    let score = |events: &[Event]| {
        rank::personalized(
            &items,
            &a,
            &[],
            Weights::default(),
            DAY + 10,
            2,
            |_| true,
            &model,
            events,
        )
        .into_iter()
        .find(|r| r.index == 1)
        .unwrap()
        .score
    };
    let plain = score(&[]);
    assert!((score(&[event(0, Action::Save, DAY)]) - (plain + 0.1).min(1.0)).abs() < 1e-12);
    assert_eq!(score(&[event(0, Action::Less, 0)]), plain);
    assert_eq!(score(&[event(0, Action::Less, DAY + 11)]), plain);
}

#[test]
fn trends_require_three_history_days_and_count_only_title_words() {
    let now = 30 * DAY;
    let mut items: Vec<Item> = (0..700)
        .map(|i| {
            let mut it = item(
                i,
                &format!("Robotics AI experiment{i} cs.ai stat.ml cs lg"),
                now - 1,
            );
            it.kind = Kind::Paper;
            it.sources = vec!["metadataonly".into()];
            it.categories = vec!["cs.AI".into(), "cs.LG".into(), "categoryonly".into()];
            it.text = "Robotics robotics discovery 트랜스포머".into();
            it
        })
        .collect();
    items.push(item(700, "baseline", now - 2 * DAY));
    items.push(item(701, "baseline", now - 3 * DAY));
    items.push(item(702, "baseline", now - 16 * DAY));
    items.push(item(703, "baseline", now + DAY));
    let analysis = Analysis::build(&items);
    assert!(trend::trending(&items, &analysis, now, 100).is_empty());
    items.push(item(704, "baseline", now - 4 * DAY));
    let analysis = Analysis::build(&items);
    let trends = trend::trending(&items, &analysis, now, 100);
    for excluded in [
        "cs",
        "cs.ai",
        "cs.lg",
        "lg",
        "stat.ml",
        "ml",
        "metadataonly",
        "categoryonly",
        "트랜",
        "discovery",
        "트랜스포머",
    ] {
        assert!(!trends.iter().any(|t| t.term == excluded), "{excluded}");
    }
    for included in ["robotics", "ai"] {
        assert!(
            trends.iter().any(|t| t.term == included && t.count == 700),
            "{included}"
        );
    }
}
