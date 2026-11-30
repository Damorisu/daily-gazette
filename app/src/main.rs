fn main() {
    let mut args = std::env::args().skip(1);
    let mut dir = std::path::PathBuf::from("data");
    let mut smoke = false;
    let mut exit_after = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data" => {
                dir = args.next().expect("--data 뒤에 폴더가 필요함").into();
            }
            "--smoke" => smoke = true,
            "--exit-after" => {
                exit_after = args.next().and_then(|value| value.parse::<u64>().ok());
                if exit_after.is_none() {
                    eprintln!("--exit-after 뒤에 초 단위 정수가 필요함");
                    std::process::exit(2);
                }
            }
            _ => {
                eprintln!("사용법: gazette-app [--data 폴더] [--smoke] [--exit-after 초]");
                std::process::exit(2);
            }
        }
    }
    if let Err(error) = gazette::ui::run_with_exit_after(&dir, smoke, exit_after) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
