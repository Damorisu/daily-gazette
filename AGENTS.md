# AGENTS.md

이 저장소에서 일하는 모든 에이전트(claude, codex, agy)와 사람이 따르는 규칙이다.

## 프로젝트

- 논문·IT 뉴스·허깅페이스 소식을 모아 보는 iPhone 앱. Rust 코어 + SwiftUI.
- 계획과 설계: `PLAN.md`. 설계를 바꾸면 같은 PR에서 PLAN.md도 고친다.
- 구조: `core/`(Rust 코어 라이브러리), `cli/`(Mac용 CLI), `ios/`(Xcode 프로젝트, 4단계부터), `tests/fixtures/`(소스 응답 샘플).

## 명령

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p gazette-cli -- --data data fetch    # 소스를 받아 data/에 저장
cargo run -p gazette-cli -- --data data list     # 저장된 항목 보기
```

## 코드 규칙

- 외부 크레이트 없이 직접 만든다. 새 의존성은 직접 만들기 어려운 이유를 PR 본문의 "의존성" 칸에 적을 때만 넣는다.
- `unsafe`는 C ABI 경계(`core/src/ffi.rs`)에만 둔다.
- 네트워크 코드는 코어에 넣지 않는다. 코어는 받은 바이트를 해석만 한다.
- 소스 파서를 고치면 `tests/fixtures/`의 샘플로 테스트를 함께 고친다. 샘플은 실제 응답을 잘라 쓰고, 손으로 만든 샘플은 파일 안에 그렇다고 적는다.
- 문서와 주석은 한국어 평서문으로 짧게 쓴다.

## 형상관리

- 형상관리(git, GitHub 작업)는 codex가 역할명 `git`으로 한다. claude는 git 명령을 직접 쓰지 않는다.
- 원격: `https://github.com/Damorisu/daily-gazette` (기본 브랜치 `main`).
- `main`에는 직접 push하지 않는다. 모든 변경은 PR로 들어간다. `main`은 항상 CI를 통과한 상태다.
- 이슈·마일스톤: PLAN.md 8장의 단계마다 마일스톤 하나와 이슈 하나(`stage` 라벨)를 둔다. 단계 밖의 일은 따로 이슈를 연다(`bug`, `enhancement`, `docs`, `ci`).
- 브랜치: `stage-<번호>-<이름>`(예: `stage-1-collect`), 그 밖에는 `fix/<이름>`, `docs/<이름>`, `ci/<이름>`.
- 커밋 메시지: Conventional Commits. `feat(core): ...`, `fix(cli): ...`, `docs: ...`, `test: ...`, `ci: ...`, `chore: ...`, `refactor: ...`. 제목은 영어 명령문 72자 이내, 본문은 필요할 때만.
- PR:
  - 템플릿을 채우고 본문에 `Closes #<이슈>`를 쓴다. 마일스톤과 라벨을 붙인다.
  - CI(`fmt · clippy · test`, `iOS 타깃 빌드`)가 통과하고 검토를 마친 뒤 squash merge한다. 병합한 브랜치는 지운다.
  - 검토는 codex가 PR diff를 보고 PR에 리뷰 코멘트로 남긴다. 명백한 오류는 같은 브랜치에서 고친다.
- 단계가 끝나면 `main`에 `v0.<단계>.0` 태그를 달고 GitHub Release에 변경 요약을 쓴다.

## 작업 기록

- `WORKLOG.md`에 날짜별로 남긴다: 한 일, 확인한 것(테스트·CI 결과), 남은 일. PR마다 한 항목을 추가한다.
