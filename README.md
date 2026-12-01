# Daily Gazette

[![CI](https://github.com/Damorisu/daily-gazette/actions/workflows/ci.yml/badge.svg)](https://github.com/Damorisu/daily-gazette/actions/workflows/ci.yml)

A personal Android app for phones and tablets that collects and ranks papers, tech news, and Hugging Face updates using algorithms without LLMs.

The app UI is in Korean.

| Android | Mac preview |
| :---: | :---: |
| <img src="docs/images/android.png" width="300" alt="Android screen"> | <img src="docs/images/desktop.png" width="300" alt="Mac preview screen"> |
| Today tab (light mode): rising keywords and grouped stories | The same Slint UI in a desktop window (dark mode) |

| Android tablet |
| :---: |
| <img src="docs/images/tablet.png" width="620" alt="Android tablet screen"> |
| Landscape tablet: cards in three columns |

## What it does

- **Source collection**: Collects arXiv, Hugging Face (papers, models, and Spaces), Hacker News, GeekNews, and RSS/Atom feeds.
- **Story grouping, tags, and key sentences**: Groups duplicate stories by arXiv ID, URL, and title similarity (MinHash and LSH), and attaches TF-IDF tags and TextRank key sentences.
- **Behavior-based interest and diverse ranking**: Learns interest via logistic regression from open, save, hide, and more/less actions without LLMs, and ranks items using popularity, freshness, MMR diversity, and exploration slots.
- **Rising keywords and search**: Shows rising keywords by comparing the last 24 hours against the previous 14 days, and searches stored items directly with an inverted index and BM25.
- **Fresh on open, widget, and backup**: Fetches the latest stories when the app opens and hourly in the background (`RefreshJob`), shows Today's top 8 items in a home screen widget, and supports JSON backup export/import.

## Architecture

```mermaid
flowchart TD
    SRC["Sources (internet)"] -->|ureq fetch| ENG["app engine (Rust · global engine)"]
    ENG --> CORE["core (parsing · dedup · ranking · learning · storage · no external crates)"]
    CORE --> UI["Slint UI (Rust)"]
    CORE <--> STORE[("App directory (jsonl · json)")]

    subgraph ANDROID["Android bridge"]
        JAVA["Java bridge (RefreshJob · Widget · Backup)"]
        NA["NativeActivity"]
    end

    JAVA -->|JNI| ENG
    NA -->|runs libgazette.so| UI
```

## Layout

| Path | Role |
| --- | --- |
| `core/` | Rust core with no external crates: fetch planning, parsing, deduplication, text analysis, ranking and learning, storage, JSON API |
| `app/` | Rust app (`libgazette.so`): Slint UI, parallel `ureq` fetching, global engine, JNI boundary, Mac desktop preview |
| `android/` | Minimal Android bridge without AndroidX or Gradle: `NativeActivity` manifest, `RefreshJob`, home screen widget, SAF backup |
| `cli/` | Mac CLI (`gazette-cli`) with no external crates; fetches with `curl` and inspects ranking, search, trends, and evaluation |
| `scripts/` | APK cross-build, packaging, and signing (`build-apk.sh`), host JNI test (`jni-host-test.sh`), and CI emulator smoke run (`android-smoke.sh`) |

## Install

Requires Android 8.0 (API 26) or later on a phone or tablet. Download `gazette.apk` from [Releases](https://github.com/Damorisu/daily-gazette/releases), allow installing apps from unknown sources, and install it.

To update, install a newer `gazette.apk` over the existing one; saved items, learning history, and settings are preserved.

## Build

Requirements: `rustup`, Android SDK and NDK, JDK 17+. The commands below run tests, launch the Mac preview, build the APK, and check CLI rankings:

```sh
cargo test --workspace
cargo run -p gazette-app -- --data data
scripts/build-apk.sh
cargo run -p gazette-cli -- --data data rank
```

## License

Licensed under the [MIT License](LICENSE).

The UI uses Slint under its Royalty-free license, attributed in the app settings screen.
