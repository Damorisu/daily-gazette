# AGENTS.md

이 저장소에서 일하는 모든 에이전트(claude, codex, agy)와 사람이 따르는 규칙이다.

## 프로젝트

- 논문·IT 뉴스·허깅페이스 소식을 모아 보는 Android 앱(APK). Rust 코어 + Slint 화면·ureq 받기 + Java 프레임워크 연결.
- 계획과 설계: `PLAN.md`. 설계를 바꾸면 같은 PR에서 PLAN.md도 고친다.
- 구조: `core/`(Rust 코어 라이브러리), `cli/`(Mac용 CLI), `app/`(Slint 앱·받기·JNI), `android/`(Java 백업·위젯·작업 연결, AndroidX·Gradle 없음), `tests/fixtures/`(소스 응답 샘플).

## 명령

- 검사: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- 소스를 받아 `data/`에 저장: `cargo run -p gazette-cli -- --data data fetch`
- 저장된 항목 보기: `cargo run -p gazette-cli -- --data data list --kind paper`
- 소스별 상태: `cargo run -p gazette-cli -- --data data sources`
- 검색·같은 소식·항목 자세히: `gazette-cli --data data search <질의>`, `dupes`, `show <항목 id>`
- 앱 검사: `cargo test -p gazette-app`, 데스크톱 미리보기: `cargo run -p gazette-app -- --data data`, 3초 실행: `cargo run -p gazette-app -- --data data --smoke`
- Linux 기본 멤버는 `core`, `cli`다. GUI 시스템 라이브러리가 있는 Mac에서 앱을 포함한 워크스페이스 전체 검사를 한다.
- 오늘 순위: `gazette-cli --data data rank --explain` (탭: `--kind paper|model|news|post`, 조정: `--keywords`, `--weights 0.5,0.3,0.2`, `--lambda 0.7`)

- 행동 기록: `gazette-cli --data data mark <action> <항목 id>`
- 떠오르는 키워드·평가: `gazette-cli --data data trend`, `gazette-cli --data data eval`

## 코드 규칙

- `core`는 외부 크레이트 없이 직접 만든다. 앱은 Slint 1.19.x(글꼴·입력·IME·액티비티)와 ureq 3(rustls·ring·webpki-roots TLS)만 직접 의존한다. Slint Royalty-free 2.0 조건에 따라 설정에 `AboutSlint`를 둔다. 새 의존성은 직접 만들기 어려운 이유를 PR 본문의 "의존성" 칸에 적을 때만 넣는다.
- `unsafe`는 JNI 경계(`app/src/android.rs`)에만 둔다. 디스패치 로직은 안전한 `core/src/api.rs`에 둔다.
- 네트워크 코드는 코어에 넣지 않는다. 코어는 받은 바이트를 해석만 한다.
- 주석을 쓰지 않는다(`//`, `///`, `//!`, 설정·템플릿 파일의 주석 포함). 의도는 이름, 타입, 테스트로 드러낸다. 설명이 필요한 설계는 PLAN.md에 쓴다. 도구가 만드는 파일(`Cargo.lock`의 머리말, `project.pbxproj`의 첫 줄 `// !$*UTF8*$!`과 Xcode가 덧붙이는 표시)은 예외로 두고 손대지 않는다.
- 소스 파서를 고치면 `tests/fixtures/`의 샘플로 테스트를 함께 고친다. 샘플은 실제 응답을 잘라 쓰고, 손으로 만든 샘플은 파일 이름 끝에 `_handmade`를 붙인다.
- 문서는 한국어 평서문으로 짧게 쓴다. `README.md`만 영어로 쓴다.

## 형상관리

- 커밋 메시지와 PR 본문에 공동 작성자 줄(`Co-Authored-By`)이나 도구 생성 표시를 넣지 않는다. 저장소 기여자는 주인 한 명이다. 다른 작성자로 커밋을 만드는 도구(Dependabot 등)는 쓰지 않는다.

- 형상관리(git, GitHub 작업)는 codex가 역할명 `git`으로 한다. claude는 git 명령을 직접 쓰지 않는다.
- 원격: `https://github.com/Damorisu/daily-gazette` (기본 브랜치 `main`).
- `main`에는 직접 push하지 않는다. 모든 변경은 PR로 들어간다. `main`은 항상 CI를 통과한 상태다.
- 이슈·마일스톤: PLAN.md 8장의 단계마다 마일스톤 하나와 이슈 하나(`stage` 라벨)를 둔다. 단계 밖의 일은 따로 이슈를 연다(`bug`, `enhancement`, `docs`, `ci`).
- 브랜치: `stage-<번호>-<이름>`(예: `stage-1-collect`), 그 밖에는 `fix/<이름>`, `docs/<이름>`, `ci/<이름>`.
- 커밋 메시지: Conventional Commits. `feat(core): ...`, `fix(cli): ...`, `docs: ...`, `test: ...`, `ci: ...`, `chore: ...`, `refactor: ...`. 제목은 영어 명령문 72자 이내, 본문은 필요할 때만.
- PR:
  - 템플릿을 채우고 본문에 `Closes #<이슈>`를 쓴다. 마일스톤과 라벨을 붙인다.
  - CI(`fmt · clippy · test`, `Android 빌드`)가 통과하고 검토를 마친 뒤 squash merge한다. 병합한 브랜치는 지운다.
  - 검토는 codex가 PR diff를 보고 PR에 리뷰 코멘트로 남긴다. 명백한 오류는 같은 브랜치에서 고친다.
- 단계가 끝나면 `main`에 `v0.<단계>.0` 태그를 달고 GitHub Release에 변경 요약을 쓴다.

## 작업 기록

- `WORKLOG.md`에 날짜별로 남긴다: 한 일, 확인한 것(테스트·CI 결과), 남은 일. PR마다 한 항목을 추가한다.
