# hold-survey

Measures how much Cargo dependency compilation is duplicated across a fleet of repos, and estimates how much disk that duplication costs.

## Why it exists

Before you cap, dedupe, or share a Cargo build commons, you need to know what the waste actually is. A laptop running 190-plus Rust repos compiles serde, tokio, and clap once per repo — but how much of those gigabytes is the same artifact built again and again, and how much is genuinely distinct? Guessing leads to the wrong fix.

hold-survey answers that with a number instead of an intuition. It reads every repo's lockfile and `target/` directory, finds the packages built in many repos at the same version, and estimates the bytes you'd reclaim if each were built once. It changes nothing — it's the measurement that justifies the rest of the `hold-*` family.

## Install

```sh
cargo install --path .
```

## Usage

```sh
# Scan ~/wintermute and print the report as JSON.
hold-survey

# Scan specific roots and print a human-readable table.
hold-survey --root ~/wintermute --root ~/work --format table

# Pin the scan timestamp for reproducible output.
hold-survey --scanned-at 2026-01-01T00:00:00Z
```

The root defaults to `~/wintermute` and `--root` is repeatable. The scan timestamp can also come from the `HOLD_SCANNED_AT` environment variable. Output is JSON by default; `--format table` prints the human-readable view.

## What it reports

The report has four parts:

- **summary** — total `target/` bytes, the sum of per-repo dependency builds, an estimated *union* size (each package counted once), and the estimated reclaimable bytes (the gap between the two). Includes disk used-percent and free bytes when available.
- **repos** — per repo: toolchain, total target size, dependency vs incremental bytes, and package count.
- **hot_packages** — the top packages built in the most repos, with their version, multiplicity, and estimated footprint. These are the duplication you'd target first.
- **warnings** — anything that made a repo only partially measurable.

The union and reclaimable figures are estimates, computed from lockfile package identity and measured `target/` sizes — they bound the opportunity, they don't promise an exact post-dedup size. Duplication is bucketed by toolchain, because artifacts only share across repos built with the same toolchain.

## How it works

hold-survey discovers repos under each root, parses each `Cargo.lock` for the exact `(name, version, source)` of every package, measures each repo's `target/` (splitting dependency-build bytes from incremental), then groups identical packages across repos to compute multiplicity and the estimated reclaimable bytes. It is read-only end to end.

## Where it fits

hold-survey is the diagnostic at the front of the `hold-*` family that manages the wintermute fleet's shared Cargo target:

- **hold-survey** — measures dependency duplication across the fleet (this repo)
- **hold-migrate** — drains private `target/` dirs into the shared hold
- **hold-anchor** — deduplicates artifacts across machines
- **hold-guard** — bounds the shared hold's budget with LRU eviction

Survey first to size the problem; then migrate, anchor, and guard to fix it.
