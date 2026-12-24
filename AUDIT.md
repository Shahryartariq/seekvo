# Seekvo audit, 2026-12-24

A repair and completion pass over the whole repo: the landing site at the root and the search
engine in `engine/`. Measured and checked on sherry's PC (Windows 11, Node 24.15, npm 11.12,
Rust 1.97.0 as pinned by `engine/rust-toolchain.toml`). CI uses Node 22.

## What the project is

Seekvo is a Windows app in development for instant file search, a disk map, duplicate cleanup
and local-AI tidying, for people who want their files found and tidied without anything leaving
their PC. Two projects share the repo:

- **Landing site** (repo root): Next.js 16.4 App Router, React 19, TypeScript strict,
  hand-written CSS, Vitest, ESLint. One static page plus robots, sitemap, icon and share images.
- **Engine** (`engine/`): Rust 2024 crate `seekvo-engine` with one dependency (`memchr`). A
  command-line tool that indexes a whole NTFS drive by reading its file table, follows the change
  journal, saves the index, and searches with ranking.

There is no app window yet and nothing to download. That is deliberate and stated on the page.

### User-facing flows

Site:

1. Read the page: hero, disk map, copies, tidy-up, privacy, build order, follow.
2. Search the sample drive: type words, use `ext:`, see matches highlighted, sizes, the count
   and how long it took; empty and no-match states.
3. Click an example search.
4. Follow the build: the GitHub links.
5. Share the page: title, description, canonical, Open Graph and Twitter images.
6. Hit a missing page (404).

Engine (command line): `drive`, `watch` (with `--saved`), `image`, `scan`, `bench`, `help`, and
the errors for a wrong command line.

### Finished, half-built, stubbed

- Finished: the landing page and its demo, the engine's readers, index, ranking, live updates and
  saved index.
- Sample data on purpose: the demo's made-up drive, disk map, copies and rename suggestions are
  labelled as samples. They are not stubs.
- Planned, not started: the Tauri app window, folder sizes for the disk map, duplicate finding,
  local-AI tidying, search by meaning. These are roadmap work and are written up as proposals in
  the PR report, not built here.
- No TODOs, dead buttons, empty handlers or unhandled routes were found.

## Baseline, before any change

| Check | Result |
| --- | --- |
| `npm ci` | passes; `npm audit`: 1 critical, 1 low (both dev-only) |
| `npm run lint` | passes |
| `npm run typecheck` | passes |
| `npm test` | 19 of 19 pass |
| `npm run build` | passes, all 7 routes static |
| `cargo fmt --check` | passes |
| `cargo clippy --all-targets -- -D warnings` (1.97.0) | passes |
| `cargo clippy` on Rust 1.100 (current stable) | fails: 4 `chunks_exact_to_as_chunks` errors |
| `cargo test` (1.97.0, Windows, not administrator) | 120 of 120 pass |
| Browser walk of the page (production build) | no console errors, no overflow at 320 px |
| Lighthouse (mobile, one local run) | performance 88, accessibility 100, best practices 100, SEO 100 |

Lighthouse detail (mobile emulation, 4× CPU slowdown, against `next start` on this PC):
LCP 1.2 s, CLS 0, TBT 480 ms, speed index 2.0 s.

## Findings

Status is one of: **fixed**, **deferred** (with the reason) or **won't fix**.

| Id | Severity | Location | Problem | Fix | Status |
| --- | --- | --- | --- | --- | --- |
| S-01 | medium | `src/lib/search.ts:18` | The demo treats `notes\todo` as one word, so the match it finds has nothing highlighted, and `notes/todo` finds nothing at all. The engine splits words on `\` and `/` (`engine/src/query.rs:34`), so the demo behaves differently from the real thing. | Split words on both separators and drop repeats, as the engine does. | fixed |
| S-02 | low | `src/lib/search.ts:99` | `formatSize` rounds after choosing the unit, so 1,048,575 bytes shows as "1024 KB" and 102,359 bytes as "100.0 KB". | Pick the unit and the number of digits from the rounded value. | fixed |
| S-03 | critical (dev only) | `package-lock.json` | `cross-spawn` 7.0.0–7.1.0 (command injection on Windows, GHSA-ghv9-86vm-4v8m and others) and `minimatch` 11.0.6–11.0.9 (low). Both come in through ESLint, not the shipped page. | `npm audit fix` (lockfile only). | fixed |
| A-01 | medium | `src/app/page.tsx:49` | No skip link. Keyboard users tab through the header link before reaching the search field. | Add a "Skip to the demo" link that appears on focus. | fixed |
| A-02 | medium | `src/app/globals.css:196` | The search field's placeholder is 4.15:1 against white (needs 4.5:1). | Drop the 0.8 opacity: 6.65:1. | fixed |
| A-03 | medium | `src/app/globals.css:201` | The search field's focus ring is pink on white, 1.92:1 (needs 3:1), and it is a box shadow with `outline: none`, so it disappears in Windows high-contrast mode. | Pink ring with a pine outer edge, and a transparent outline that forced-colors mode turns visible. | fixed |
| A-04 | low | `src/components/SearchDemo.tsx:93` | The results list has no name, so a screen reader announces an unnamed list. | Name it "Sample results". | fixed |
| C-01 | low | `src/app/page.tsx:170` | "Seekvo is at the design stage" is out of date: the search engine is written and tested. | Say the engine is written and the app window comes next. No download is promised. | fixed |
| Q-01 | low | `src/app/layout.tsx:6`, `robots.ts:3`, `sitemap.ts:3` | The site address is worked out in three places. | One `src/lib/site.ts`, with tests for robots and sitemap. | fixed |
| SEO-01 | low | `src/app/layout.tsx` | No structured data. Google uses `WebSite` data to show the site name in results. | Add a small `WebSite` JSON-LD block, escaped as the Next.js guide says. | fixed |
| F-01 | low | `src/app/` | A missing page shows Next's unstyled default 404 with no way back. | A `not-found.tsx` in the page's own style with a link home. | fixed |
| T-01 | medium | repo | No browser tests. Every user flow is checked by hand only. | Playwright tests for every flow, run in CI. | fixed |
| E-01 | low | `engine/src/main.rs:143` | `drive 1` or `drive é:` is taken as a drive letter, and the error comes later from Windows. | Accept only A to Z. | fixed |
| E-02 | low | `engine/src/main.rs:128` | A mistyped option such as `--limt 5` is silently searched for as the words "--limt" and "5". | Refuse unknown options with the usage text. | fixed |
| E-03 | low | `engine/src/snapshot.rs:80`, `mft.rs:494`, `mft.rs:584`, `ntfs.rs:424` | Clippy on current stable Rust (1.100) fails on four `chunks_exact(N)` calls, so the next toolchain bump breaks CI. | Use `as_chunks::<N>()` (stable since 1.88, the crate's minimum). Same results. | fixed |
| P-01 | low | page | TBT 480 ms in a mobile Lighthouse run, mostly React start-up and style/layout. No hot spot in this repo's code: the demo builds 2,394 sample rows once and the DOM has 440 elements. | Deferred: see below. | deferred |
| SEC-01 | low | `next.config.ts` | No Content-Security-Policy. | Won't fix now: see below. | won't fix |
| A-05 | low | `src/components/SearchDemo.tsx:89` | The result count (`role="status"`) is announced after every keystroke. | Won't fix: it is short and it is the point of the demo. | won't fix |

Every fixed bug has a test that failed before the fix: S-01 and S-02 in `src/lib/search.test.ts`,
Q-01 and SEO-01 in `src/lib/site.test.ts`, A-01 to A-04, C-01, SEO-01 and F-01 in `e2e/`,
E-01 and E-02 in `engine/src/main.rs` and `engine/tests/cli.rs`. E-03 was caught by clippy on
Rust 1.100; a new test pins the saved-index check value so the change cannot break saved files.

### After the fixes

Checked on the same PC on the same day, from a clean install (`node_modules`, `.next` and
`engine/target` deleted first).

| Check | Before | After |
| --- | --- | --- |
| `npm audit` | 1 critical, 1 low | 0 |
| Lint, typecheck, build | pass | pass |
| Site unit tests | 19 pass | 31 pass |
| Browser tests (desktop and phone) | none | 51 pass, 1 skipped (Tab key on a phone) |
| Engine `fmt` and `clippy` on 1.97.0 | pass | pass |
| Engine `clippy` on 1.100 | 4 errors | pass |
| Engine tests (Windows) | 120 pass | 138 pass |
| Lighthouse, one mobile run each | 88 / 100 / 100 / 100 | 89 / 100 / 100 / 100 |
| LCP, TBT, CLS | 1.2 s, 480 ms, 0 | 0.9 s, 440 ms, 0 |

Lighthouse runs vary by tens of milliseconds, so the small change in LCP and TBT is noise: no
fix here targeted speed. The engine's own benchmark (`bench`, 1.1 million made-up entries) was
run three times on `main` and three times on this branch, alternating, on this PC (Intel Core
i5-13500HX, 16 GB, Samsung NVMe SSD): the ranges overlap for every search and every change
(for example `invoice` 9.5 to 12.4 ms on `main`, 7.6 to 12.3 ms on the branch), so there is no
measurable difference. These are search timings on a made-up drive, not a real drive read.

### Reasons for deferred and won't-fix

- **P-01.** The page is static, small (204 KiB in all) and scores 100 on everything but
  performance. The blocking time is mostly React's own start-up. The two candidate changes,
  loading the fonts through `next/font/local` so they are preloaded, and trimming 14 KiB of
  legacy polyfills, each need a measured before-and-after over several runs and are not worth
  the risk in a repair pass. Worth a look when the page next changes.
- **SEC-01.** The page has no forms, no user content, no third-party scripts and no cookies. A
  CSP that Next.js can live with needs either `'unsafe-inline'` scripts (little gain) or nonces
  (which turns the static page into a server-rendered one on every request). Revisit when
  analytics or a waitlist form is added, since those bring third-party code.

### Checked and fine

- Security headers: `nosniff`, `X-Frame-Options: DENY`, referrer policy, permissions policy,
  no `X-Powered-By`.
- Snapshot, `$MFT` and change-journal parsing in the engine are bounds-checked and already have
  damaged-input tests; every `unsafe` block has a safety comment.
- Engine data structures fit the access pattern (struct of arrays, one `memmem` scan per word).
  Known limits are documented in `engine/README.md`.
- Root and engine READMEs agree on the measured numbers.
- No secrets in the repo; `.env*` is ignored.

## Missing features

Necessary (a core flow cannot be completed without it):

- **The app itself.** Someone who wants Seekvo cannot use it yet: there is no window, only the
  engine's command line. This is the next agreed step (Tauri) and is far too large for this pass.
  Proposal in the PR report.
- On the site, every flow can be completed.

Recommended (people would expect it):

- Small, built here: a styled 404 page (F-01), a skip link (A-01), site name in search results
  (SEO-01).
- Awaiting sherry's decision, not built: a waitlist for release news (needs an email method), a
  licence file.
- Large, proposals only: folder sizes for the disk map, duplicate finding, a CI step that uploads
  a release `.exe` for real-SSD numbers.
