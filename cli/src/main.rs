use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use gazette_core::item::{Item, Kind};
use gazette_core::rank::{self as ranking, Weights};
use gazette_core::text::Analysis;
use gazette_core::{Core, Request, Response, time};

const USAGE: &str = "\
gazette-cli — 논문·IT 뉴스·허깅페이스 소식 모으기

사용법:
  gazette-cli [--data 폴더] fetch [--force]
  gazette-cli [--data 폴더] list [--kind 종류] [--source 소스] [--limit 개수]
  gazette-cli [--data 폴더] mark <action> <항목 id>
  gazette-cli [--data 폴더] trend
  gazette-cli [--data 폴더] eval
  gazette-cli [--data 폴더] sources
  gazette-cli [--data 폴더] search <질의> [--limit 개수]
  gazette-cli [--data 폴더] dupes
  gazette-cli [--data 폴더] show <항목 id>
  gazette-cli [--data 폴더] rank [--kind 종류] [--limit 개수] [--keywords a,b] [--weights 관심,인기,신선] [--lambda 값] [--explain]

  --data     저장 폴더 (기본: data)
  --force    갱신 간격과 조건부 요청을 무시하고 모두 받는다
  --kind     paper | model | space | news | post
  --source   소스 키 (sources 명령에 나오는 키)
  --limit    보여 줄 개수 (기본: 30)
  --keywords 관심 키워드 (기본: config.json의 keywords)
  --weights  합성 점수 가중치 (기본: 0.5,0.3,0.2)
  --lambda   MMR λ (기본: 0.7)
  --explain  점수 구성을 함께 보인다";

const KST: i64 = 9 * time::HOUR;
const PAUSE: Duration = Duration::from_millis(1000);

struct Args {
    data: PathBuf,
    command: String,
    force: bool,
    kind: Option<Kind>,
    source: Option<String>,
    limit: usize,
    rest: Vec<String>,
    keywords: Option<Vec<String>>,
    weights: Weights,
    explain: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        data: PathBuf::from("data"),
        command: String::new(),
        force: false,
        kind: None,
        source: None,
        limit: 30,
        rest: Vec::new(),
        keywords: None,
        weights: Weights::default(),
        explain: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} 뒤에 값이 필요함"));
        match a.as_str() {
            "--data" => args.data = PathBuf::from(value("--data")?),
            "--force" => args.force = true,
            "--kind" => {
                let k = value("--kind")?;
                args.kind = Some(Kind::parse(&k).ok_or_else(|| format!("모르는 종류: {k}"))?);
            }
            "--source" => args.source = Some(value("--source")?),
            "--keywords" => {
                let k = value("--keywords")?;
                args.keywords = Some(
                    k.split(',')
                        .map(|w| w.trim().to_string())
                        .filter(|w| !w.is_empty())
                        .collect(),
                );
            }
            "--weights" => {
                let w = value("--weights")?;
                let parts: Vec<f64> = w
                    .split(',')
                    .map(|x| x.trim().parse::<f64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| format!("가중치가 아님: {w}"))?;
                let [interest, popularity, freshness] = parts[..] else {
                    return Err(format!("가중치는 세 개여야 함: {w}"));
                };
                args.weights = Weights {
                    interest,
                    popularity,
                    freshness,
                    ..args.weights
                };
            }
            "--lambda" => {
                let l = value("--lambda")?;
                args.weights.lambda = l.parse().map_err(|_| format!("λ가 아님: {l}"))?;
            }
            "--explain" => args.explain = true,
            "--limit" => {
                let n = value("--limit")?;
                args.limit = n.parse().map_err(|_| format!("개수가 아님: {n}"))?;
            }
            "-h" | "--help" => return Err(String::new()),
            cmd if !cmd.starts_with('-') && args.command.is_empty() => {
                args.command = cmd.to_string()
            }
            word if !word.starts_with('-') => args.rest.push(word.to_string()),
            other => return Err(format!("모르는 인자: {other}")),
        }
    }
    if args.command.is_empty() {
        return Err(String::new());
    }
    validate_weights(args.weights)?;
    Ok(args)
}

fn validate_weights(w: Weights) -> Result<(), String> {
    let components = [w.interest, w.popularity, w.freshness];
    let sum: f64 = components.iter().sum();
    if components.iter().any(|v| !v.is_finite() || *v < 0.0) || !sum.is_finite() || sum <= 0.0 {
        return Err("가중치는 유한한 음이 아닌 수이고 합이 양수여야 함".into());
    }
    if !w.lambda.is_finite() || !(0.0..=1.0).contains(&w.lambda) {
        return Err("λ는 0~1의 유한한 수여야 함".into());
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("오류: {e}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = Core::open(&args.data).and_then(|mut core| match args.command.as_str() {
        "mark" => {
            if args.rest.len() != 2 {
                return Err("mark <action> <항목 id>가 필요하다".into());
            }
            let action = gazette_core::events::Action::parse(&args.rest[0])
                .ok_or_else(|| "모르는 행동".to_string())?;
            core.record(gazette_core::events::Event {
                item_id: args.rest[1].clone(),
                action,
                at: time::now(),
            })
            .map(|recorded| println!("기록: {recorded}"))
        }
        "trend" => {
            let analysis = Analysis::build(core.items());
            for t in gazette_core::text::trend::trending(
                core.items(),
                &analysis,
                time::now(),
                args.limit,
            ) {
                println!("{}\t{}\t{:.3}", t.term, t.count, t.z);
            }
            Ok(())
        }
        "eval" => {
            let analysis = Analysis::build(core.items());
            let days = ranking::learn::evaluate(core.items(), &analysis, core.events().events())?;
            for d in &days {
                println!(
                    "UTC 일 {}\tprecision@10 {:.3}\t인기 {:.3}",
                    d.day, d.precision, d.baseline
                );
            }
            println!(
                "평균\tprecision@10 {:.3}\t인기 {:.3}",
                days.iter().map(|d| d.precision).sum::<f64>() / days.len() as f64,
                days.iter().map(|d| d.baseline).sum::<f64>() / days.len() as f64
            );
            Ok(())
        }
        "fetch" => fetch(&mut core, args.force),
        "list" => {
            list(&core, &args);
            Ok(())
        }
        "sources" => {
            sources(&core);
            Ok(())
        }
        "search" => search(&core, &args),
        "dupes" => {
            dupes(&core);
            Ok(())
        }
        "show" => show(&core, &args),
        "rank" => {
            rank(&core, &args);
            Ok(())
        }
        other => Err(format!("모르는 명령: {other}")),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("오류: {e}");
            ExitCode::FAILURE
        }
    }
}

fn fetch(core: &mut Core, force: bool) -> Result<(), String> {
    let plan = core.fetch_plan(time::now(), force);
    if plan.is_empty() {
        println!("받을 소스가 없다(모두 갱신 간격 안이다). --force로 강제할 수 있다.");
        return Ok(());
    }
    let tmp = create_temp_dir().map_err(|e| e.to_string())?;
    let mut failed = 0;
    for (i, req) in plan.iter().enumerate() {
        if i > 0 {
            thread::sleep(PAUSE);
        }
        let (resp, body) = curl(req, &tmp);
        let r = core.ingest(&resp, &body, time::now());
        match &r.error {
            None if r.status == 304 => println!("{:<12} 변화 없음(304)", r.source),
            None => println!(
                "{:<12} {}개 읽음 (새 항목 {}, 갱신 {})",
                r.source, r.parsed, r.new, r.updated
            ),
            Some(e) => {
                failed += 1;
                println!("{:<12} 실패: {e}", r.source);
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    let pruned = core.prune(time::now())?;
    if pruned > 0 {
        println!("오래된 항목 {pruned}개를 지웠다.");
    }
    println!("저장된 항목: {}개", core.items().len());
    if failed == plan.len() {
        Err("모든 소스가 실패했다".to_string())
    } else {
        Ok(())
    }
}

fn create_temp_dir() -> std::io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = std::env::temp_dir().join(format!(
            "gazette-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn curl_command(req: &Request, head: &Path, body: &Path) -> Command {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "-sS",
        "-L",
        "--compressed",
        "--globoff",
        "--proto",
        "=http,https",
        "--proto-redir",
        "=http,https",
        "--max-time",
    ])
    .arg(format!("{}", req.timeout_ms.div_ceil(1000)))
    .arg("-D")
    .arg(head)
    .arg("-o")
    .arg(body)
    .args(["-w", "%{http_code}\n%{url_effective}"]);
    for (k, v) in &req.headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.arg("--").arg(&req.url);
    cmd
}

fn curl(req: &Request, tmp: &Path) -> (Response, Vec<u8>) {
    let safe: String = req
        .id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let head = tmp.join(format!("{safe}.head"));
    let body = tmp.join(format!("{safe}.body"));
    let mut cmd = curl_command(req, &head, &body);
    let failed = Response {
        request_id: req.id.clone(),
        status: 0,
        final_url: req.url.clone(),
        headers: Vec::new(),
    };
    let out = match cmd.output() {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            eprintln!(
                "{}: curl 실패: {}",
                req.id,
                String::from_utf8_lossy(&o.stderr).trim()
            );
            return (failed, Vec::new());
        }
        Err(e) => {
            eprintln!("curl을 실행할 수 없음: {e}");
            return (failed, Vec::new());
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut lines = stdout.lines();
    let status = lines
        .next()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    let final_url = lines.next().unwrap_or(&req.url).to_string();
    let headers = fs::read_to_string(&head)
        .map(|h| parse_headers(&h))
        .unwrap_or_default();
    let bytes = fs::read(&body).unwrap_or_default();
    (
        Response {
            request_id: req.id.clone(),
            status,
            final_url,
            headers,
        },
        bytes,
    )
}

fn parse_headers(raw: &str) -> Vec<(String, String)> {
    let last = raw
        .split("\r\n\r\n")
        .filter(|b| !b.trim().is_empty())
        .last()
        .unwrap_or("");
    last.lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Paper => "논문",
        Kind::Model => "모델",
        Kind::Space => "스페이스",
        Kind::News => "뉴스",
        Kind::Post => "글",
    }
}

fn signal_summary(it: &Item) -> String {
    const SHOWN: [(&str, &str); 5] = [
        ("hn.points", "HN"),
        ("hf.upvotes", "추천"),
        ("hf.trending", "트렌드"),
        ("hf.likes", "좋아요"),
        ("hn.comments", "댓글"),
    ];
    SHOWN
        .iter()
        .filter_map(|(k, label)| it.signal(k).map(|v| format!("{label} {v:.0}")))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn list(core: &Core, args: &Args) {
    let mut items: Vec<&Item> = core
        .items()
        .iter()
        .filter(|it| args.kind.is_none_or(|k| it.kind == k))
        .filter(|it| args.source.as_ref().is_none_or(|s| it.sources.contains(s)))
        .collect();
    items.sort_by_key(|it| std::cmp::Reverse(it.published));
    let analysis = Analysis::build(core.items());
    let index = position_map(core.items());
    for it in items.iter().take(args.limit) {
        print_item(it, &analysis.tags(index[it.id.as_str()], TAGS));
    }
    println!("{}개 중 {}개", items.len(), items.len().min(args.limit));
}

const TAGS: usize = 4;
const SIMILAR_MIN: f32 = 0.1;

fn position_map(items: &[Item]) -> HashMap<&str, usize> {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.id.as_str(), i))
        .collect()
}

fn print_item(it: &Item, tags: &[String]) {
    println!(
        "[{}] {}  {}  ({})",
        kind_label(it.kind),
        time::format_date(it.published, KST),
        signal_summary(it),
        it.sources.join(", ")
    );
    println!("    {}", it.title);
    if !tags.is_empty() {
        let shown: Vec<String> = tags.iter().map(|t| format!("#{t}")).collect();
        println!("    {}", shown.join(" "));
    }
    println!("    {}", it.url);
}

fn search(core: &Core, args: &Args) -> Result<(), String> {
    let query = args.rest.join(" ");
    if query.trim().is_empty() {
        return Err("검색어가 필요함".to_string());
    }
    let items = core.items();
    let analysis = Analysis::build(items);
    let hits = analysis.search(&query, args.limit);
    for (i, score) in &hits {
        print!("{score:>6.2} ");
        print_item(&items[*i], &analysis.tags(*i, TAGS));
    }
    println!("\"{query}\": {}개", hits.len());
    Ok(())
}

fn dupes(core: &Core) {
    let items = core.items();
    let analysis = Analysis::build(items);
    for group in &analysis.clusters {
        println!("같은 소식 {}곳", group.len());
        for &i in group {
            println!(
                "    [{}] {}  ({})",
                kind_label(items[i].kind),
                items[i].title,
                items[i].sources.join(", ")
            );
        }
    }
    println!("묶음 {}개", analysis.clusters.len());
}

fn show(core: &Core, args: &Args) -> Result<(), String> {
    let id = args.rest.first().ok_or("항목 id가 필요함")?;
    let items = core.items();
    let index = position_map(items);
    let &i = index
        .get(id.as_str())
        .ok_or_else(|| format!("항목이 없음: {id}"))?;
    let analysis = Analysis::build(items);
    let it = &items[i];
    print_item(it, &analysis.tags(i, 6));
    if !it.authors.is_empty() {
        println!("    저자: {}", it.authors.join(", "));
    }
    for l in &it.links {
        println!("    {}: {}", l.label, l.url);
    }
    let key = analysis.key_sentences(it, 2);
    if !key.is_empty() {
        println!("핵심 문장");
        for s in key {
            println!("    {s}");
        }
    }
    if let Some(group) = analysis.cluster(i) {
        println!("같은 소식");
        for &j in group.iter().filter(|&&j| j != i) {
            println!("    {}  ({})", items[j].title, items[j].id);
        }
    }
    println!("비슷한 항목");
    for (j, sim) in analysis
        .similar(i, 5)
        .into_iter()
        .filter(|(_, s)| *s >= SIMILAR_MIN)
    {
        println!("    {sim:.2}  {}  ({})", items[j].title, items[j].id);
    }
    Ok(())
}

fn sources(core: &Core) {
    let now = time::now();
    for (s, st) in core.source_states() {
        let last = if st.last_fetch == 0 {
            "받은 적 없음".to_string()
        } else {
            format!("{}분 전", (now - st.last_fetch) / time::MINUTE)
        };
        let error = st
            .last_error
            .map(|e| format!(" · 오류: {e}"))
            .unwrap_or_default();
        println!(
            "{:<28} {:<20} 항목 {:>3} · {last}{error}",
            s.key, s.name, st.last_count
        );
    }
}

fn rank(core: &Core, args: &Args) {
    let items = core.items();
    let analysis = Analysis::build(items);
    let keywords = args
        .keywords
        .clone()
        .unwrap_or_else(|| core.config().keywords.clone());
    let kinds: Option<Vec<Kind>> = args.kind.map(|k| match k {
        Kind::Model | Kind::Space => vec![Kind::Model, Kind::Space],
        other => vec![other],
    });
    let model = ranking::learn::Model::train(items, &analysis, core.events().events());
    let hidden = core.events().hidden();
    let list = ranking::personalized(
        items,
        &analysis,
        &keywords,
        args.weights,
        time::now(),
        args.limit,
        |it| !hidden.contains(&it.id) && kinds.as_ref().is_none_or(|ks| ks.contains(&it.kind)),
        &model,
        core.events().events(),
    );
    for (pos, r) in list.iter().enumerate() {
        let it = &items[r.index];
        let story = if r.story_size > 1 {
            format!("  같은 소식 {}곳", r.story_size)
        } else {
            String::new()
        };
        print!("{:>3}. ", pos + 1);
        print_item(it, &analysis.tags(r.index, TAGS));
        if args.explain {
            println!(
                "    점수 {:.3} = 관심 {:.2} · 인기 {:.2} · 신선 {:.2} · 노출 {}일 · 배수 {:.3}{story}",
                r.score,
                r.interest,
                r.popularity,
                r.freshness,
                r.impression_days,
                r.seen_multiplier
            );
        } else if !story.is_empty() {
            println!("   {story}");
        }
    }
    let label = if keywords.is_empty() {
        "없음".to_string()
    } else {
        keywords.join(", ")
    };
    println!("{}개 · 키워드: {label}", list.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_ranking_weights() {
        for value in [f64::NAN, f64::INFINITY, -0.1] {
            assert!(
                validate_weights(Weights {
                    interest: value,
                    ..Weights::default()
                })
                .is_err()
            );
            assert!(
                validate_weights(Weights {
                    lambda: value,
                    ..Weights::default()
                })
                .is_err()
            );
        }
        assert!(
            validate_weights(Weights {
                lambda: 1.1,
                ..Weights::default()
            })
            .is_err()
        );
        assert!(
            validate_weights(Weights {
                interest: 0.0,
                popularity: 0.0,
                freshness: 0.0,
                lambda: 0.7
            })
            .is_err()
        );
        assert!(
            validate_weights(Weights {
                interest: f64::MAX,
                popularity: f64::MAX,
                ..Weights::default()
            })
            .is_err()
        );
        for lambda in [0.0, 0.7, 1.0] {
            assert!(
                validate_weights(Weights {
                    lambda,
                    ..Weights::default()
                })
                .is_ok()
            );
        }
    }

    #[test]
    fn curl_keeps_url_as_one_positional_argument() {
        let req = Request {
            id: "test".into(),
            url: "--output=/tmp/unwanted".into(),
            headers: vec![],
            timeout_ms: 1000,
        };
        let cmd = curl_command(&req, Path::new("head"), Path::new("body"));
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args[0], "-q");
        assert_eq!(&args[args.len() - 2..], ["--", req.url.as_str()]);
        assert!(
            args.windows(2)
                .any(|a| a == ["--proto-redir", "=http,https"])
        );
    }

    #[test]
    fn temporary_directories_are_private_and_unique() {
        use std::os::unix::fs::PermissionsExt;
        let first = create_temp_dir().unwrap();
        let second = create_temp_dir().unwrap();
        assert_ne!(first, second);
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::remove_dir(first).unwrap();
        fs::remove_dir(second).unwrap();
    }
}
