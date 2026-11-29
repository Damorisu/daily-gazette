use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use gazette_core::item::{Item, Kind};
use gazette_core::{Core, Request, Response, time};

const USAGE: &str = "\
gazette-cli — 논문·IT 뉴스·허깅페이스 소식 모으기

사용법:
  gazette-cli [--data 폴더] fetch [--force]
  gazette-cli [--data 폴더] list [--kind 종류] [--source 소스] [--limit 개수]
  gazette-cli [--data 폴더] sources

  --data     저장 폴더 (기본: data)
  --force    갱신 간격과 조건부 요청을 무시하고 모두 받는다
  --kind     paper | model | space | news | post
  --source   소스 키 (sources 명령에 나오는 키)
  --limit    보여 줄 개수 (기본: 30)";

const KST: i64 = 9 * time::HOUR;
const PAUSE: Duration = Duration::from_millis(1000);

struct Args {
    data: PathBuf,
    command: String,
    force: bool,
    kind: Option<Kind>,
    source: Option<String>,
    limit: usize,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        data: PathBuf::from("data"),
        command: String::new(),
        force: false,
        kind: None,
        source: None,
        limit: 30,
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
            "--limit" => {
                let n = value("--limit")?;
                args.limit = n.parse().map_err(|_| format!("개수가 아님: {n}"))?;
            }
            "-h" | "--help" => return Err(String::new()),
            cmd if !cmd.starts_with('-') && args.command.is_empty() => {
                args.command = cmd.to_string()
            }
            other => return Err(format!("모르는 인자: {other}")),
        }
    }
    if args.command.is_empty() {
        return Err(String::new());
    }
    Ok(args)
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
        "fetch" => fetch(&mut core, args.force),
        "list" => {
            list(&core, &args);
            Ok(())
        }
        "sources" => {
            sources(&core);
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
    let pruned = core.prune(time::now(), &Default::default())?;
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
        ("hf.upvotes", "HF▲"),
        ("hf.trending", "트렌드"),
        ("hf.likes", "♥"),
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
    for it in items.iter().take(args.limit) {
        println!(
            "[{}] {}  {}  ({})",
            kind_label(it.kind),
            time::format_date(it.published, KST),
            signal_summary(it),
            it.sources.join(", ")
        );
        println!("    {}", it.title);
        println!("    {}", it.url);
    }
    println!("{}개 중 {}개", items.len(), items.len().min(args.limit));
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

#[cfg(test)]
mod tests {
    use super::*;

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
