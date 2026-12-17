# ArtServer Progress Log

## 2026-10-17 Phase 0 (investigation and choice of approach)

- Investigated VectorCraft (`~/MyTasks/RoundShape/vectorcraft`, commit `fdac986bb49b3e3a9ddd3cda4e88661a6f0aa50c`) by static reading of the source. The results are in `docs/architecture.md`.
- The project owner approved adopting Option A-2 (embed `vectorcraft-engine` as a library and build the MCP layer in ArtServer). The policy is in `docs/design-policy.md`.
- Following an external review (`docs/ARTSERVER_PROCESS_ISOLATION_REVIEW.md`), added the policy for future process isolation as chapter 12 of the design document.
- Confirmed that the latest MCP specification (2026-07-28 version) removed protocol-level sessions, and changed the design to pass working sessions around as handles (design document sections 4.4 and 4.5).

## 2026-10-17 First implementation of Phase 1 (MVP)

### Environment

| Item | Details |
|---|---|
| OS | macOS (Darwin 27.0.0, Apple Silicon) |
| Rust | 1.99.1 (installed with Homebrew's `rust`) |
| Main dependencies | vectorcraft-engine (git, pinned commit), rmcp 3.5.1, axum 0.8.9, tokio 1.53.1 |
| PDF backend | Copied the same `[patch.crates-io]` as VectorCraft, and confirmed in `Cargo.lock` that krilla and hayro-* are the craft-libs versions |

### Commands run and results

| Command | Result |
|---|---|
| `cargo fetch` | Succeeded. `Cargo.lock` was started from VectorCraft's |
| `cargo build --all-targets` | Succeeded (about 2 minutes the first time) |
| `cargo test` | All 27 passed (17 unit, 10 E2E) |
| `cargo clippy --all-targets` | No warnings |
| `cargo fmt --check` | No changes |
| Started the binary and checked with curl | `/healthz` responded, 401 without a token, 15 tools in `tools/list`, session creation → document creation → rectangle → SVG export all succeeded |

### What was implemented

- `artserver` binary (listens on 127.0.0.1. Anything other than loopback needs `--allow-public-bind`)
- MCP Streamable HTTP (`POST /mcp`). Uses rmcp and supports both the 2026-07-28 version and earlier versions. Does not issue session IDs
- `GET /healthz`
- Bearer token authentication (constant-time comparison, requires 32 characters or more)
- Host / Origin checks, body size limit (enabled through rmcp's settings)
- Working sessions (handles are issued bound to a principal, maximum count, disposal when idle)
- An engine execution thread per session (runs in order of arrival, busy error when the queue overflows, cancels when the time limit is exceeded, cancels when the client disconnects)
- Command allowlist, refusal of file path arguments, check for unknown argument keys, limits on the number of documents and on Undo history
- Confines the engine's file access to an empty temporary directory (reads only inside it, no writes at all)
- 15 tools (session, document creation, SVG import, 5 kinds of shapes, fill, move, document state, export, Undo/Redo)

### Failure cases covered by tests

| Failure case | Test |
|---|---|
| Authentication failure (no token, wrong token) | `requests_without_the_right_token_get_401` |
| Invalid Origin / Host | `foreign_origins_and_hosts_are_refused` |
| Body size exceeded | `oversized_bodies_are_refused` |
| Timeout | `a_call_over_the_time_limit_is_cancelled` |
| Invalid input (unknown session, unknown argument `path`) | `unknown_sessions_and_unknown_arguments_are_refused` |
| Drawing with no document | `drawing_without_a_document_reports_a_tool_error` |
| Limit on the number of sessions | `sessions_are_capped`, `session::tests` |
| Commands and path arguments that are not allowed | `policy::tests`, `engine_host::tests::refused_commands_never_reach_the_engine` |
| Paths that are not allowed (files linked from an SVG) | `engine_host::tests::linked_files_outside_the_roots_are_not_read` |
| Another principal's handle | `session::tests::handles_are_bound_to_their_owner` |

### Not implemented / known limitations

- TLS (assumed to be terminated at a reverse proxy), multiple users and permission management, rate limiting, process isolation
- Input and output by file path, bundling CJK fonts such as Japanese
- Work that goes over the time limit is asked to cancel, but the session stays busy until the engine stops
- `THIRD_PARTY_NOTICES.md` is a summary based on the Phase 0 audit. Before distributing binaries, the full text needs to be generated with `cargo about` or similar
- License and vulnerability checks with `cargo deny` have not been done yet

### Not yet verified

- Checking operation by actually connecting from Claude Code (the steps are already in the README. Not done because it needs to be added to the project owner's Claude Code settings)
- Building and running on Linux
- Operation with older clients (those that use `initialize` and `Mcp-Session-Id`). The E2E tests use the rmcp 3.5.1 client

### Next steps

1. Check the connection from Claude Code
2. Add `LICENSE` (MIT) (the copyright holder notation needs to be decided)
3. Introduce `cargo deny` / `cargo about` and generate the license notices
4. Build and test on Linux
5. Phase 2: decide the policy for CJK fonts such as Japanese, expand the tools (text, layers, groups, images, etc.)

## 2026-10-18 Connection check from Claude Code and fixes

### What was done

- Added `LICENSE` (MIT). The copyright holder notation is `Copyright (c) 2026 RoundShape` (decided by the project owner).
- Connected from Claude Code and checked that it works.
  - Put the token in `~/.config/artserver/token` and started with `./target/debug/artserver --token-file ~/.config/artserver/token`
  - Registered with `claude mcp add --transport http artserver ...`. It uses the default local scope, so it only appears in Claude Code started in the folder where it was registered (once it did not appear when Claude Code was started in the home folder)
  - `session_create` → `document_new` → `draw_rectangle` → `export_document` (PNG and SVG) all succeeded

### Bug found and fix

| Item | Details |
|---|---|
| Symptom | On SVG export, Claude Code showed only `{"bytes":445,"format":"svg","warnings":[]}`, and the SVG body did not arrive |
| Cause | It returned different content in the two places: the SVG body in `content` and a summary in `structuredContent`. When `structuredContent` is present, Claude Code shows that. In the MCP specification, both are meant to represent the same result |
| Fix | For SVG and PNG, return only the body, without `structuredContent`. Only when there are warnings, add `{"warnings":[...]}` as a second text (`export_result` in `src/tools.rs`). PDF unchanged |
| Tests | Added 3 unit tests. The E2E tests now check that SVG and PNG results have no `structuredContent` |
| Why it was missed | The E2E tests read `content` directly with the rmcp client, so they could not detect the difference in how Claude Code shows the result |

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets` | Succeeded |
| `cargo test` | All 30 passed (20 unit, 10 E2E) |
| `cargo clippy --all-targets` | No warnings |
| `cargo fmt --check` | No changes |
| Restarted the server and ran SVG export from Claude Code | The SVG body was shown |

### Not yet verified

- Building and running on Linux
- Operation with older clients (those that use `initialize` and `Mcp-Session-Id`)
- How a PDF export called from Claude Code is handled. It currently returns base64 in `structuredContent`, so large documents may weigh down the conversation

## 2026-10-18 License and vulnerability checks of dependencies

### What was done

- Installed cargo-deny 0.20.2 and cargo-about 0.9.2 with Homebrew.
- Created `deny.toml`.
  - Allowed licenses: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, Zlib, Unicode-3.0, BSL-1.0. IJG is also allowed, for `jpeg-encoder` only
  - Targets: macOS and Linux (aarch64, x86_64). Test-only dependencies are excluded
  - Sources: only crates.io and GitHub's storytold/vectorcraft and storytold/craft-libs
- Created `about.toml` and `about.hbs`, and replaced the summary in `THIRD_PARTY_NOTICES.md` with a version that contains the full texts (286 crates, 141 kinds of license text, about 226KB).
  - The first half is handwritten in `about.hbs`: the origin of VectorCraft, the copyright notices of the 4 bundled fonts and the full text of OFL-1.1, the full BSD-3-Clause text for Adobe CMap and the PDFium fonts, the IJG wording, and krilla's MIT notice. The full texts were inserted as is from the source files used in the build
  - The second half is generated by cargo about from `Cargo.lock`

### Commands run and results

| Command | Result |
|---|---|
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok. 1 warning (yanked, see below) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Findings and how they were handled

| Item | Details |
|---|---|
| Crates that do not ship a LICENSE file | 32 crates, including VectorCraft's 21 crates, craft-pdf and krilla, ended up with a template whose copyright holder was blank (`Copyright (c) <year> <copyright holders>`). Specified the correct files with `clarify` in `about.toml`. chrono was resolved by cargo about's built-in handling (`workarounds`) |
| Generation needs the network | alloc-stdlib, wasmi (4 crates) and wasmparser have no LICENSE in the crate, so it is fetched from the matching commit in the original repository. If the checksum does not match, generation fails, so the text cannot change silently |
| krilla | The version taken into craft-libs has no LICENSE, so it cannot be fetched automatically. Put the MIT notice from the original repository into `about.hbs` by hand. In the generated part, krilla is listed under the generic MIT text |
| Test-only dependencies | cargo deny also counts the rmcp features enabled in `[dev-dependencies]` (reqwest, aws-lc-sys, etc.). Confirmed with `cargo tree -e normal --target all` that they are not in the binary. Counting too many errs on the safe side, so this was left as is. cargo about excludes them correctly |
| Reference to VectorCraft | git dependencies pinned to a commit have no version requirement, so they trip the `wildcards` check. Allowed in `deny.toml` |
| yanked | `yoke-derive 0.8.3` has been yanked (0.8.4 exists, no reason given for the yank). It can be upgraded with `cargo update -p yoke-derive`, but this has not been done |

## 2026-10-18 Build check on Linux (GitHub Actions)

### Policy

Few people are expected to use ArtServer on Linux. Since VectorCraft also supports Linux, the build is kept passing, but tests and operation checks are not done (the project owner's decision).

### What was done

- Added `.github/workflows/build.yml`. On every push (main) and pull request, it runs `cargo build --locked` on ubuntu-latest.
  - Caches the dependency build results with Swatinem/rust-cache
  - If there is a new push on the same branch, the old run is stopped
  - The only permission is reading the repository

### Results

| Item | Details |
|---|---|
| Run | run 39084451667 (commit `bea476b`) |
| Result | Succeeded. No warnings or errors |
| Duration | About 16.5 minutes in total, of which the build took 15m 49s. Compiling and linking ArtServer itself took about 3 minutes |

- It takes long because GitHub's machines for private repositories have 2 cores, and because `opt-level = 2` is applied to dependencies even in development builds. From the second run on, the cache takes effect. When `Cargo.lock` changes, it becomes long again
- If it is too long, one option is to switch to `cargo check` (which cannot check linking)
- GitHub's notice: `ubuntu-latest` switches to Ubuntu 26 gradually from 2026-10-19

## 2026-10-18 Integrating VectorCraft's tools (text and fonts)

### Policy

Decided design policy section 1.1 (intended usage), section 4.6 (passing large data) and section 4.7 (tool structure) with the project owner. Section 4.7 is the approach of using the tool part of VectorCraft's MCP (`call_tool` and the trait `Backend`) through the GuardedBackend that ArtServer implements.

### What was done

- Added `vectorcraft-mcp` at the same commit as a dependency (only the tool part is used). No new external libraries were added.
- Added `src/backend.rs` (GuardedBackend). `engine.execute` runs after checking the allowlist, paths, arguments and number of documents; `engine.commands` returns only the allowlisted commands; `ui.render` renders with the engine's PNG export; anything else (`ui.*`, `app.*`, etc.) is refused.
- `src/engine_host.rs`: VectorCraft's tools can now run on the working session's thread under the existing file restrictions, cancellation and time limit. Combined command checking and execution into `execute_checked`.
- `src/policy.rs`: expanded the allowlist to about 75 commands. `file.new`, `document.open` and `document.export` can be used only from ArtServer's own tools. The path check also looks at the value's type (strings are refused, shape ids pass). Plugin effects are refused.
- `src/tools.rs`: exposed 16 VectorCraft tools, with the working session's `session` argument added. ArtServer's own tools are 6 (working session, `document_new`, `import_svg`, `export_document`, the new `list_fonts`). Dropped the 10 overlapping ones (the 5 shapes such as `draw_rectangle`, `set_paint`, `move_objects`, `inspect_document`, `undo`, `redo`). Also updated the server description.
- Added the startup setting `--font-dirs` (`ARTSERVER_FONT_DIRS`). In addition to the OS fonts, fonts in the specified folders are used.
- Added `vectorcraft-mcp` to `about.toml` and regenerated `THIRD_PARTY_NOTICES.md`. Updated the tool and settings tables in the README.

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline --locked` | Succeeded |
| `cargo test --offline --locked` | All 43 passed (30 unit, 13 E2E) |
| `cargo clippy --all-targets` | No warnings |
| `cargo fmt --check` | No changes |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok (the 1 yanked warning, as before) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded (`vectorcraft-mcp` was added to VectorCraft's MIT section) |

Main new tests: VectorCraft's tools work on top of GuardedBackend (Japanese text, shapes, transforms, preview); commands that are not allowed are refused from every tool; `ui.*` and `app.*` are refused; `command_list` returns only the allowlisted commands; every id in the allowlist exists in the engine; categories that are not opened up are not in the allowlist; the list of exposed tools is exactly 22; font listing and filtering.

### Observations

- Letting `Cargo.lock` update with `--offline` also moved unrelated parts (the `windows-sys` references for Windows) to older versions. Inserted only the `vectorcraft-mcp` part into the original `Cargo.lock` and confirmed that it passes with `--locked`.

### Not yet verified

- Checking from Claude Code with the new tools (ArtServer needs a restart)
- Whether Japanese text is drawn with actual Japanese fonts such as Hiragino (the tests only check text layout and export)
- Checking the number of commands by running the engine (about 760 is a static count)

## 2026-10-18 Check in Illustrator, and fix for the text weight in SVG

### What was checked

- Sent requests with curl to ArtServer running the new binary, created a document with Japanese text (Hiragino Kaku Gothic W6, Hiragino Mincho W6, Hiragino Maru Gothic W4, vertical type) and shapes, and exported SVG, SVG converted to outlines, and PDF to `~/Desktop/artserver-output/`. All fonts were "exact" (an exact match).
  - Claude Code in this conversation had not reloaded the tool list, so the new tools were not used directly from Claude Code (still not yet verified).
- When the project owner opened the files in Illustrator, the SVG converted to outlines was correct, but in the SVG that kept the text, Kaku Gothic and Mincho were shown in a thin weight (such as W3).

### Cause and fix

| Item | Details |
|---|---|
| Cause | VectorCraft's SVG export decides the weight from the style name with `vectorcraft_text::style_weight`. This function only reads English words (Light, Bold, etc.), so "W6" becomes 400, and at 400 it does not write `font-weight` |
| How it was fixed | Following the policy decided with the project owner (design policy chapter 8), copied only `vectorcraft-svg` to `vendor/vectorcraft-svg`, and made `font_descriptor` in `src/css.rs` read W0–W9 as a weight of the number × 100. It is swapped in with `[patch."https://github.com/storytold/vectorcraft"]` in `Cargo.toml` |
| Scope of impact | Only SVG (and CSS) export. The font selection logic was not changed |
| Records | `vendor/README.md` (what the fix is, steps for reapplying the patch), `vendor/patches/vectorcraft-svg.diff` (diff against the original code) |
| License | Placed VectorCraft's `LICENSE-MIT` and `LICENSE-APACHE` in the copied crate. `cargo about` also counted them as ArtServer's own license, so ArtServer's license file was specified explicitly in `about.toml` |

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline` | Succeeded. The only change to `Cargo.lock` was one line: the source of `vectorcraft-svg` |
| `cargo test --offline --locked` | All 44 passed (31 unit, 13 E2E). New test: the W6 and W3 style names become SVG `font-weight` 600 and 300, Regular gets none, and Bold stays bold |
| `cargo clippy --all-targets` / `cargo fmt --check` | No warnings / no changes |
| `cargo deny check` | All ok (the 1 yanked warning, as before) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Check after the fix

- Restarted ArtServer with the fixed binary and exported the samples again. In `sample.svg`, the Hiragino Kaku Gothic W6 and Mincho W6 text got `font-weight="600"` (Maru Gothic W4 is the normal weight, so it gets none).
- The project owner opened it in Illustrator and confirmed that Kaku Gothic and Mincho are shown in the W6 weight. An additional fix to write PostScript names was not needed.
- Reported it to upstream VectorCraft in an Issue: [storytold/vectorcraft#2873](https://github.com/storytold/vectorcraft/issues/2873). There was no duplicate report, and it was not fixed in upstream `main` (`73f40e3`) either. The project owner checked the wording, and it was posted with the project owner's permission.

### Not yet verified

- Checking from Claude Code with the new tools (the tool list needs to be reloaded)

## 2026-10-18 Passing large exports by URL

### Policy

Implemented the export part of design policy section 4.6. The file store is kept in **memory**, and the endpoint that files are fetched from is authenticated with **the same Bearer token as MCP** (decided by the project owner).

### What was done

- Added `src/files.rs`: the file store for exports (`FileStore`) and the `GET /files/{id}` endpoint.
  - Only the principal that stored a file can fetch it (other principals get 404). IDs are 32 random bytes
  - Expiry defaults to 10 minutes, the total defaults to 256MiB (refused when exceeded), 8 files per working session (when exceeded, the oldest are discarded first)
  - Expired files are discarded by a cleanup every 60 seconds, and files of closed working sessions by `session_close`
  - Host and Origin are checked against the same allowlist as `/mcp`
  - The file name is made from the document name, and a UTF-8 name is also written in `Content-Disposition`
- Added `delivery` (auto, inline, url) to `export_document`. With auto, SVG up to 32KB and PNG up to 256KB are put in the response, and PDF and anything larger is returned as a URL.
- Added the startup settings `--file-ttl-secs` and `--max-file-mib`.
- Wrote in the server description and the tool description that the URL is fetched with the token. Added a "Receiving large exports" section to the README.

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline` | Succeeded (no new dependencies, and `Cargo.lock` did not change) |
| `cargo test --offline --locked` | All 52 passed (38 unit, 14 E2E) |
| `cargo clippy --all-targets` / `cargo fmt --check` | No warnings / no changes |

Main new tests: a file is returned only to the principal that stored it, expiry, the per-working-session count limit, the total limit, deletion when a working session is closed, file names, Host and Origin checks (unit). A PDF is returned as a URL and can be fetched with a GET with the token, 401 without a token, 404 for a wrong ID, 403 for a Host or Origin that is not allowed, SVG can also be returned as a URL with `delivery: url`, 404 after the working session is closed (E2E).

### Observations

- The AI (Claude Code) does not know ArtServer's token, so to have it fetch a URL, it must be told where the token file is (described in the README). If this proves inconvenient, compare again with an approach where a short-lived URL alone is enough.

### Check in Claude Code (2026-10-18)

Restarted ArtServer and restarted Claude Code with `claude -c` (Reconnect in `/mcp` alone did not replace the tool list), and confirmed that the AI can use the new tools directly.

| What was checked | Result |
|---|---|
| `list_fonts` (filtering, list of styles) | Returned the 2 Hiragino Maru Gothic families and Hiragino Kaku Gothic W0–W9 |
| `add_text` (Japanese, with a font specified) | Placed text in Kaku Gothic and Maru Gothic |
| `command_run` (`text.setStyle`, `text.setText`, `text.fonts`) | Changing to W6, replacing the text and checking the fonts in use all worked |
| `command_run` with a command that is not allowed (`prefs.set`) | Refused with "not allowed" |
| `render_preview` | The preview image was shown |
| `export_document` (PDF) | A URL was returned instead of the content. Fetched the PDF (about 13KB) with curl with the token; 401 without the token |

- In the conversation resumed with `claude -c`, the AI still saw the old descriptions of existing tools (such as `export_document`) (the `delivery` argument was not visible). It works with the default delivery, so this did not affect the check, but a new conversation should show the latest descriptions.
- The AI could fetch the URL because it knew where the token file was. In other environments, it needs to be told the location, as described in the README.

## 2026-10-18 Changed receiving exports to URLs that need no token

### Background

After the check in Claude Code, the project owner opened the returned URL in a browser and got `unauthorized` (the designed behavior, since a token was required). Browsers and clients that cannot run curl (such as Claude Desktop) could not fetch it, and the AI also had to be told where the token is, so by the project owner's decision the approach was changed to "fetchable with the URL alone (with an expiry)".

### What was done

- `src/files.rs`: stopped checking the principal that stored the file, so it can be fetched with the URL's ID (256 random bits) alone. It can be fetched any number of times until it expires (default 10 minutes) (deleting the file after one fetch was not adopted, because link prefetching could delete it). Added headers so that it is never opened inside the browser and is always downloaded (`Content-Security-Policy: sandbox`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`).
- `src/lib.rs`: moved `/files/{id}` outside the token check. Kept the Host and Origin checks.
- `src/tools.rs`: updated the server description, the `export_document` description and the response wording (`auth` → `note`) to match not needing a token.
- Updated the README and the design policy (sections 4.6 and 13.2).

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline` | Succeeded |
| `cargo test --offline --locked` | All 52 passed (38 unit, 14 E2E). The E2E tests checked that the PDF can be fetched without a token (and fetched twice), the security headers, 404 for a wrong ID, 403 for a Host or Origin that is not allowed, and 404 after the working session is closed |
| `cargo clippy --all-targets` / `cargo fmt --check` | No warnings / no changes |

### Check in a browser

Restarted ArtServer, exported a PDF from Claude Code, and the project owner opened the returned URL in a browser. It downloaded as `browser-download-test.pdf` without a token.

## 2026-10-18 Added `--public-url`

### Background

Behind a reverse proxy, the export URL depended on the proxy settings (whether it passes `Host` and `X-Forwarded-Proto`), and setups that add a path prefix (such as `/artserver/`) were not supported. At the project owner's instruction, added `--public-url` (`ARTSERVER_PUBLIC_URL`), which sets the externally visible URL at startup.

### What was done

- `src/config.rs`: added `--public-url`. Only a full http or https URL is accepted, and user info and queries are not accepted (if it is wrong, the server does not start). A trailing `/` is removed. The host name is added to `--allowed-hosts` automatically.
- `src/tools.rs`, `src/lib.rs`: when `--public-url` is set, the export URL is built by appending `/files/{id}` to it. Otherwise, it is built from `Host` and `X-Forwarded-Proto` as before.
- Updated the README (settings table, reverse proxy explanation) and the design policy (section 4.6).

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 54 passed (39 unit, 15 E2E). New tests: the `--public-url` check and automatic addition of the host name (unit); with `--public-url` set, the URL becomes `https://example.com/artserver/files/…`, and ArtServer itself serves it at `/files/…` (E2E) |
| `cargo clippy --all-targets` / `cargo fmt --check` | No warnings / no changes |

## 2026-10-18 Build check on Windows (GitHub Actions, manual run)

- Added `.github/workflows/build-windows.yml`. It runs `cargo build --locked` on `windows-latest` (no tests). For private repositories, Windows machines use up the free quota about twice as fast as Linux, so it does not run on push and runs only when started manually (`gh workflow run build-windows.yml` or the Actions screen).
- The first run (run 39120244900) succeeded. No warnings or errors. About 34 minutes in total, of which the build took 32m 20s. `vendor/vectorcraft-svg` was also swapped in and built on Windows.
- This confirmed that the build passes on all three: macOS, Linux and Windows. Operation on Windows (running on a real machine) is not yet verified.

## 2026-10-18 Updated VectorCraft to v0.13.1

### Policy

The project owner chose the official release v0.13.1 as the target (commit `904f0fe5227bd987d55319e89a38b4b8f046998c`, published 2026-10-18, 142 commits ahead of the previous pin `fdac986`). A release point is used rather than the latest main (`797e899`).

### What changed and how it was handled

| Item | Details |
|---|---|
| commit | Raised the 4 VectorCraft entries in `Cargo.toml` and the dependency in `vendor/vectorcraft-svg/Cargo.toml` to `904f0fe` |
| PDF patches and build settings | Same in VectorCraft v0.13.1 (craft-libs `ca50d63`). Unchanged |
| New dependency | `craft-docpath` (craft-libs, rev `82a24b0`. Decides whether a path saved in a document may be opened). `vectorcraft-svg` uses it, so it was added to the `Cargo.toml` in `vendor/`. Added its license setting to `about.toml` |
| `vendor/vectorcraft-svg` | Copied the v0.13.1 code again. Upstream's `font_descriptor` had changed to look at the variable font `wght` axis first, so instead of applying the diff, read the code and reapplied the patch by hand, then recreated the diff file. #2873 is still not fixed in v0.13.1 |
| yoke-derive | Upgraded from 0.8.3 (yanked) to 0.8.4. The `cargo deny` yanked warning went away |
| ArtServer's code | No changes needed (the public API changed little, and the names of VectorCraft's MCP tools are the same) |
| License notices | Updated the VectorCraft and craft-libs entries in `about.hbs` and regenerated |

### Commands run and results

| Command | Result |
|---|---|
| `cargo fetch` | Succeeded |
| `cargo build --all-targets --locked` | Succeeded (no warnings or errors, about 1m 14s) |
| `cargo test --locked` | All 54 passed (39 unit, 15 E2E). Includes checks that every allowlisted command exists in the v0.13.1 engine, that the 16 VectorCraft tools are exposed, and the SVG weight fix |
| `cargo clippy --all-targets` / `cargo fmt --check` | No warnings / no changes |
| `cargo deny check` | All ok (no warnings) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Builds on GitHub Actions

| Environment | Result |
|---|---|
| Linux (automatic on push, run 39123583009) | Succeeded. No warnings or errors. About 12.5 minutes in total, of which the build took 10m 45s |
| Windows (manual, run 39123684572) | Succeeded. No warnings or errors. About 33 minutes in total, of which the build took 28m 33s (long even with the cache, because all VectorCraft crates were rebuilt) |

### Checking operation from Claude Code

Restarted ArtServer with the v0.13.1 binary and checked from Claude Code. Everything worked as before.

| What was checked | Result |
|---|---|
| `list_fonts`, `draw_shape` (star), `transform` (move and rotate), `add_text` (Kaku Gothic, Mincho) | Worked |
| `command_run` (W6 with `text.setStyle`, `text.setText`, `text.fonts`) | Worked. Both fonts exact |
| `command_run` with a command that is not allowed (`prefs.set`) | Refused |
| `render_preview` | The preview image was shown |
| `export_document` (SVG) | The body was returned, and the Kaku Gothic and Mincho text had `font-weight="600"` (the `vendor/` fix still works in v0.13.1). Since v0.13.1, text is written with `<tspan>` |
| `export_document` (PDF) | A URL was returned and could be fetched without a token. Hiragino Kaku Gothic W6 and Mincho W6 were embedded |

### Next steps

1. Upload for import (when import of PDF or `.ai` is allowed. Design policy section 4.6)

## 2026-10-19 What exported files record about VectorCraft

### Background

The project owner asked whether the "VectorCraft" that PDFs record shows on the page, and whether `.ai` and `.vectorcraft` record it too. Checked by exporting from a temporary ArtServer (`target/debug/artserver` on port 18471, stopped afterwards) and by reading the VectorCraft v0.13.1 source.

### Results

| Format | What is recorded | How it was checked |
|---|---|---|
| PDF | Creator and Producer `VectorCraft`, in the document information and in XMP (`xmp:CreatorTool`, `pdf:Producer`). Nothing on the page: it shows only in the document properties | Exported and read with `pdfinfo` |
| PDF | The embedded file `vectorcraft-editing.vectorcraft` (the native document, with `"generator":"VectorCraft 0.13.1"`), described as "VectorCraft editing data". Written because of VectorCraft's PDF setting `preserve_editing` | Exported and extracted |
| VectorCraft's `.ai` | A PDF that always carries the editing data (`encode_ai` forces `preserveEditing`), with the same Creator and Producer | Source |
| `.vectorcraft` | `"generator": "VectorCraft <version>"` at the top of the JSON (`crates/format/src/lib.rs:352`) | Source |
| Legacy `.ai` (PostScript) | `%%Creator: VectorCraft <version>` (`crates/eps/src/legacy_ai.rs:168`) | Source |
| SVG / PNG | None. PNG has only `Title` and `Creation Time` | Exported |

- VectorCraft writes these names as fixed strings; ArtServer has no setting for them. The licenses (MIT OR Apache-2.0) neither require nor forbid them, and VectorCraft's brand terms cover only the ArtCraft marks. How to handle them is still open (design policy section 13.2, #6).
- ArtServer can't export `.ai` or `.vectorcraft`, and it opens only SVG. If PDF import were allowed, the editing data in ArtServer's PDFs could serve for saving work and resuming it later (not tried).

## 2026-10-19 English for the project

### Policy

The project owner decided that ArtServer is not aimed at Japan only. The docs, code comments, config comments and commit messages are in English from now on. The READMEs keep a Japanese copy.

### What was done

- `README.md` and `vendor/README.md`: full English translations. The Japanese versions moved to `README.ja.md` and `vendor/README.ja.md`, with language links at the top. Fixed three outdated points in both languages: the status (Phase 2 in progress, MVP done), PDF export (a download URL by default, not Base64) and the platforms (Linux and Windows are build-checked only).
- Translated the five documents in `docs/`. Compared each with the original by script: the line counts, headings, table rows, code spans and URLs are the same, apart from the intended changes. Aligned three wordings between the documents.
- Translated the comments in `src/`, `tests/`, `Cargo.toml`, `about.toml`, `deny.toml`, the GitHub Actions workflows (including the step names) and `vendor/vectorcraft-svg/Cargo.toml`. `artserver --help` is now in English.
- Generalized Japan-specific wording: `example.co.jp` → `example.com` (code, tests, READMEs, docs), and "Japanese fonts" as a general requirement → "CJK fonts such as Japanese". Facts about specific Japanese fonts (Hiragino, the W0–W9 weights) stay. Japanese strings that are test data stay.
- Design policy chapter 11: Phase 2 is in progress since 2026-10-18, with what is done and what remains. Added both changes to its revision history.

### Commands run and results

| Command | Result |
|---|---|
| `cargo fmt --check` | No changes, after `cargo fmt` put one assertion in `src/config.rs` on a single line (it fits with the shorter domain) |
| `cargo clippy --all-targets --offline --locked` | No warnings |
| `cargo test --offline --locked` | All 54 passed (39 unit, 15 E2E) |
| Parsing the edited TOML and YAML files | ok |
| `cargo deny check` | Not run: `cargo-deny` was not found in this shell. Only comments changed in `deny.toml` |

- Committed as `8327012`, `8ae30fa` and `ab006a9` and pushed to main. The Linux build on GitHub Actions could not be checked with `gh` (HTTP 404: `gh` is logged in with a different account from the SSH alias used for push).

## 2026-10-19 Notes from reviewing concurrency and sessions (no changes)

Found while explaining how concurrent requests and working sessions are handled. Nothing was changed.

- There is no process-wide limit on concurrent heavy work, which design policy section 5.3 plans. Up to 8 working sessions can export at once, each with up to 2 rendering threads.
- The time limit (`--call-timeout-secs`) also counts the time a request waits in the queue, so a request can time out before it starts.
- The queue depth (8) has no command-line setting.
- No test covers working sessions running in parallel or the busy error.
- The server description tells the AI to call `session_create` first but doesn't mention `session_close`, so working sessions most likely end by idle disposal (30 minutes) and count toward the limit of 8 until then.
- `LocalSessionManager` is passed to rmcp but not used, because legacy session mode is off. `NeverSessionManager` would state that intent.

### Next steps

1. Upload for import (when import of PDF or `.ai` is allowed. Design policy section 4.6)
2. Decide how exported files record "VectorCraft" (design policy section 13.2, #6)
3. Check the name "ArtServer" for trademark conflicts before publishing (design policy section 13.2, #7)

## 2026-10-19 Decided to leave "VectorCraft" in exported files as is

- The project owner decided to keep what VectorCraft writes into exported files unchanged (design policy section 13.2, #6): the PDF Creator and Producer stay "VectorCraft", and PDFs keep the embedded editing data. The other options were "ArtServer" for both, and Creator "ArtServer" with Producer "VectorCraft". Changing them would have needed an option upstream, a patched copy of the PDF crate in `vendor/`, or rewriting the PDF after export.

### Next steps

1. Upload for import (when import of PDF or `.ai` is allowed. Design policy section 4.6)
2. Check the name "ArtServer" for trademark conflicts before publishing (design policy section 13.2, #7)

## 2026-10-19 Trademark check for the name "ArtServer"

A preliminary check before publishing (design policy section 13.2, #7). It is not a legal clearance by a patent attorney.

| Where | Result |
|---|---|
| USPTO ([official search](https://tmsearch.uspto.gov/)) | No live marks. ARTSERVER (serial 75042242, class 42, filed 1996) was abandoned in 1997, and the two ARTSERVE marks (classes 35, 41, 45) were cancelled. No VECTORCRAFT mark. The live ARTCRAFT marks belong to unrelated companies (toys, lighting, film) |
| J-PlatPat ([trademark search](https://www.j-platpat.inpit.go.jp/t0100), searched by the project owner) | Mark text ARTSERVER: 0 hits. Similar pronunciation アートサーバー: 7 hits, none of them アートサーバー. The closest is AUTO SERVER (owner: 株式会社オートサーバー, a used-car trading company; registrations 5913670 and 6530958). Its class 9 includes similarity group 11C01, which covers computer programs, but the project owner judged the names not similar: the first sound (アー / オー) and the meaning (art / auto) differ |
| Products with similar names | Blackdove "Art Server" (hardware that shows digital art on a display) and Trimble TruckMate "ART Server" (an API server for logistics). No software named ArtServer in vector graphics or MCP |
| Package names | `artserver` is free on crates.io, npm, PyPI and Homebrew. GitHub has about 20 small personal repositories named artserver. artserver.com is a parked domain |
| Not checked | EU (EUIPO / TMview), WIPO, other countries |

- Conclusion: no conflict found, and the name ArtServer stays. Registering "ArtServer" as a trademark in Japan would need a patent attorney's review, because AUTO SERVER covers software.
- ArtCraft names its apps "…Craft" (such as VectorCraft), so ArtServer is unlikely to be taken for an ArtCraft product. The README states that ArtServer is not an official VectorCraft derivative.

### Next steps

1. Upload for import (when import of PDF or `.ai` is allowed. Design policy section 4.6)

## 2026-10-19 Upload for import

### Policy

The project owner chose option A of four: a URL made by a tool. The others were an upload endpoint that takes the Bearer token, a fixed inbox folder, and fetching from a web URL. Import is opened without process isolation, for the users design policy section 1.1 assumes (trusted, in one organization), with limits on size, time and formats; section 12.4 was revised to say so. The project owner's long-term idea, a server-side image library to place images from, is recorded in design policy section 4.6 (not scheduled).

### What was done

- `src/uploads.rs` (new): `PUT /uploads/{id}` receives one file as the raw body, with no token (the ID in the URL is the key). `GET /uploads/{id}` shows a page with a file chooser whose script (`/uploads/upload.js`) sends the file to the same URL; the page may run only that script and talk only to this server. The format is told from the first bytes: PDF (including `.ai` saved with PDF compatibility), SVG, PNG and JPEG; anything else gets 415. Host and Origin are checked as for `/files/`, and this server's own origin also passes, for the page.
- `src/files.rs`: the file store also holds uploads, sharing the total limit, the expiry and the deletion on `session_close` with exports, and keeping at most 8 per working session (counted apart from exports). An upload takes one file, and only its own working session can use it. `base_url` moved here from `src/tools.rs`, and the Host and Origin checks are shared with the upload endpoint.
- `src/tools.rs`: new tools `upload_create`, `open_upload` (`document.open` with the contents as data) and `place_upload` (`file.place`, always embedded). The server description explains the steps. `import_svg` now refuses an argument that isn't SVG, since the engine picks its reader from the contents.
- `src/policy.rs`: `file.place` is ArtServer-only. `document.open` and `file.place` take only data (`name` and `dataBase64`) whose name ends in svg, pdf, ai, png or jpg, and never a link.
- `src/config.rs`: `--max-upload-mib` (`ARTSERVER_MAX_UPLOAD_MIB`, default 64). `src/lib.rs`: the upload routes, with that body limit.
- README (English and Japanese): the new tools and setting, and a section on sending files. Design policy: sections 4.6, 4.7, 6.3, 12.4 and 13.2, and chapter 11.

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline --locked` | Succeeded. No new dependencies; `Cargo.lock` is unchanged |
| `cargo test --offline --locked` | All 62 passed (45 unit, 17 E2E). New tests: the upload store (one file, own session only, never served as an export, shared limits, deletion), telling formats from contents, the names the engine gets, the own-origin rule (unit); exporting a PDF and a PNG, sending them back, opening the PDF and placing the PNG, refusal for another session, deletion on close; 415, 413, 404, 403 for Host and Origin, the page with its policy and script, a PUT from the server's own origin, `import_svg` refusing a PDF (E2E) |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Check against the running server

Started `target/debug/artserver`, drew a star, exported a PDF, sent it back with `upload_create` and a PUT (4,015 bytes, format pdf), and opened it with `open_upload`. The result had `"restored": true` and no warnings: the engine reopened the document from the editing data in the PDF, not as plain artwork. So a PDF from ArtServer can serve for saving work and continuing it later. The E2E test now checks `restored` too.

### Not yet verified

- Claude Code using the new tools (ArtServer needs a restart, and Claude Code a new conversation to see the new tools)
- The browser page in a real browser (the tests check that the page, its policy and the script are served, and that a PUT with the server's own Origin passes)
- Illustrator `.ai` files and PDFs from other apps (the tests use ArtServer's own PDF and PNG)
- `cargo deny check` (`cargo-deny` was not found in this shell; no dependencies were added)

### Next steps

1. Check uploads from Claude Code and from a browser, with real `.ai` and PDF files

## 2026-10-19 .ai and .vectorcraft export

### Policy

At the project owner's suggestion, added these before trying uploads from Claude Code, since both can be tested by sending the export back. The `.ai` is PDF-compatible only (the project owner's choice): VectorCraft can also write the legacy PostScript `.ai` (the Illustrator 7.0 format, the only one Adobe published), which Illustrator edits as objects, but it turns Japanese text into outlines and drops transparency, so it is not written. Design policy section 4.6.

### What was done

- `src/tools.rs`: `export_document` takes `ai` and `vectorcraft`. Both always come back as a URL (`delivery: inline` gives Base64) and download as `application/octet-stream`, so that browsers keep the file name. `.vectorcraft` files are written compressed. The tool descriptions say how Illustrator opens the `.ai`.
- `src/policy.rs`: `ai` and `vectorcraft` are export formats; `aiVersion` other than `pdf` is refused; `.vectorcraft` data may be opened or placed.
- `src/uploads.rs`: accepts `.vectorcraft`, told by VectorCraft's own test (`vectorcraft_format::sniff`). `vectorcraft-format` became a direct dependency at the same commit; it was already in `Cargo.lock` and in the license notices, so nothing new is built or listed.
- `src/files.rs`: export file names drop a known file extension from the document title. The new E2E test found this: a document opened from `poster.ai` is titled `poster.ai`, so its export was named `poster.ai.vectorcraft`.
- README (English and Japanese) and design policy (section 4.6, chapter 11).

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --all-targets --offline` | Succeeded. `Cargo.lock` changed by one line (ArtServer lists `vectorcraft-format`) |
| `cargo test --offline --locked` | All 63 passed (45 unit, 18 E2E). New E2E test: export `.ai` and `.vectorcraft` (a URL, the file name, the content type, a PDF and a gzip stream inside), send each back and open it: the same format, no warnings, the colour kept, and the `.ai` restored from its editing data. Unit tests extended: the export formats and `aiVersion` in the allowlist, `.vectorcraft` told from its contents, file names from titles that end in an extension |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Not yet verified

- Opening the exported `.ai` in Illustrator (VectorCraft's source says one clipped group per page)
- Opening the exported `.vectorcraft` in the VectorCraft desktop app
- Using uploads and the new formats from Claude Code and from a browser

### Next steps

1. Check uploads and the new export formats from Claude Code and from a browser, with real `.ai` and PDF files, and open the exported `.ai` in Illustrator

## 2026-10-19 Checking uploads and the new formats (server, browser, Illustrator)

### Against a running server

Started `target/debug/artserver` and drove it with a script. The test document had a blue rectangle, an orange ellipse at 50% opacity, a green star with a stroke, "ArtServer テスト" in Hiragino Sans W6, "Hello, Illustrator" in Inter, and a second layer. Both fonts were exact. The exported files went to `~/Desktop/artserver-output/` for the project owner.

| What was checked | Result |
|---|---|
| Export `.ai` (15,804 bytes) | No warnings |
| Send the `.ai` back and open it | `restored: true`. The two layers and six objects, with their names, matched the original |
| Export `.vectorcraft` (2,568 bytes, compressed), send it back and open it | The layers and objects matched the original |
| Place the `.ai` into another document | One group, with the warning "text was converted to outlines" (placed text becomes outlines) |
| Place a PNG fitted into a rectangle | Placed at the given size |

- `draw_shape` takes opacity in percent (0–100). The first run passed 0.5 by mistake (an error in the script, not in the server), which made the ellipse nearly invisible; rerun with 50.

### In a browser (Chrome)

Opened an upload URL, chose the `.ai` and sent it: the PUT returned 200, the page said "Sent. You can close this page…", and `open_upload` gave `restored: true`. Opening the URL again shows that the file has been sent.

- The automation tool's clicks did not trigger the Send button, while a click dispatched in the page did, so the page works. A click by a person is not yet verified.
- The browser tool can upload only files in folders this session can read, so the `.ai` was copied from the desktop to the session's scratchpad first.

### In Illustrator (the project owner)

The project owner opened `artserver-check.ai` in Illustrator and judged it good.

Clicking with the Selection tool showed no selection, unlike art drawn in Illustrator. With simpler files (one rectangle, and three shapes) the Layers panel showed why: the art sat in a `<Clip Group>` whose clipping path was VectorCraft's PDF layer form box (±32,767 pt, `crates/pdf/src/forms.rs`), next to an empty `<Clip Group>` made from the form's marker (an empty clip at x = −32,000). A click selected the outer group, whose selection box was far off-screen. Illustrator showed its own "レイヤー 1", not the file's "Layer 1", so it doesn't make PDF layers its own. The same drawings exported as PDF (which has no PDF layers) opened as plain `<Path>` items directly in the layer and selected normally. A rectangle still differs from one drawn in Illustrator: it is a `<Path>`, not a live `<Rectangle>`, because PDF can't say that a path is a rectangle and Illustrator's own editing data is undocumented. Hence the next entry.

The English line was set in Inter (`Inter-Regular` embedded), which is not installed on this Mac. Inter is one of the Latin families VectorCraft compiles into the program (feature `bundled-fonts`, `crates/text/src/fontdb.rs`: Source Sans 3, Source Serif 4, Inter, JetBrains Mono; nine files). ArtServer registers them before the OS fonts, so it has them on any machine, and so does the VectorCraft app; Illustrator sees only the installed fonts. The test used Inter on purpose because it is always there, but a file meant for Illustrator should use fonts installed on the client.

### Found

- The bundled fonts appear in `list_fonts` like installed ones, and Source Sans 3 (bundled) is the default when no font is given. A file using them looks right in Illustrator (the PDF part embeds the glyphs), but editing the text there reports a missing font. Options: (A) mark the bundled fonts in `list_fonts`, (B) tell the AI in the server description to use installed fonts for files people will edit, (C) change the default font. Not decided.

### Not yet verified

- Claude Code using the new tools
- A person clicking Send on the upload page
- Opening the exported `.vectorcraft` in the VectorCraft desktop app
- Real `.ai` files from Illustrator and PDFs from other apps

### Next steps

1. Decide how to handle the bundled fonts (A, B, C above)
2. Check from Claude Code in a new conversation, with real `.ai` and PDF files

## 2026-10-19 .ai without PDF layers

### What was done

- `src/tools.rs`: `export_document` passes `createLayers: false` for `.ai`. VectorCraft's `.ai` writer turns PDF layers on only when the caller doesn't say otherwise (`crates/engine/src/cmd/fileio/save.rs:435`), so VectorCraft's code is unchanged. The document's layers stay in the editing data.
- The E2E test of the `.ai` and `.vectorcraft` round trip now gives the document a second layer, checks that the `.ai` has no PDF layers (`/OCProperties`), and checks that both formats reopen with both layers.
- README (English and Japanese) and design policy section 4.6: how Illustrator opens the `.ai`, and why it has no PDF layers.
- Regenerated `ai-1-shape.ai`, `ai-3-shapes.ai` and `artserver-check.ai` in `~/Desktop/artserver-output/`. They have no PDF layers; the only form left in `artserver-check.ai` is the transparency group of the 50% ellipse.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 63 passed (45 unit, 18 E2E) |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |
| The check script against the rebuilt server | The `.ai` reopened with `restored: true` and the same layers and objects |

### Not yet verified

- The regenerated `.ai` files in Illustrator

## 2026-10-19 Checking again from the start (after the .ai change)

The project owner cleared `~/Desktop/artserver-output/`, and the checks were run again with the server built from `233ca3f`. The English line now used Helvetica Neue, which is installed on the Mac, instead of the bundled Inter.

| What was checked | Result |
|---|---|
| Fonts | Helvetica Neue and Hiragino Sans W6, both exact |
| Export `.ai` (13,073 bytes) | No warnings, no PDF layers; embedded fonts HelveticaNeue and HiraginoSans-W6 |
| Send the `.ai` back and open it | `restored: true`; the two layers and six objects, with their names, matched the original |
| Send the `.vectorcraft` back and open it | The layers and objects matched the original |
| Place the `.ai` and a PNG into another document | One group (placed text becomes outlines), and the PNG at the given size |
| Send the `.ai` from Chrome's upload page | "Sent…", then `open_upload` gave `restored: true` (the Send button was again pressed from inside the page) |
| Illustrator (the project owner) | `ai-1-shape.ai`, `ai-3-shapes.ai` and `artserver-check.ai` were fine: the shapes select one by one, and the fonts are not missing |

### Next steps

1. Decide how to handle the bundled fonts (options A, B, C in the check entry above)
2. Check from Claude Code in a new conversation, with real `.ai` and PDF files

## 2026-10-19 Marking the bundled fonts (options A and B)

### Policy

The project owner chose options A and B from the check entry above: mark the bundled fonts in `list_fonts`, and tell the AI in the server description. Option C (changing the default font) was left for later. Design policy section 7.4.

### What was done

- `src/fonts.rs` (new): the families built into the program and not installed on the OS. The built-in families come from a font database without font folders, which holds only those, so nothing is hard-coded; a built-in family counts as installed when some style of it is read from a font file (the OS or `--font-dirs`). Worked out once, on a blocking thread.
- `src/tools.rs`: `list_fonts` adds `bundled`, the listed families that are built in only (after `query`), or, with `family`, whether that family is. The tool description and the server description tell the AI to use installed families for files people will edit, and to name a font for every text (text without one is set in the built-in Source Sans 3).
- README (English and Japanese) and design policy section 7.4.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 64 passed (46 unit, 18 E2E). New: the built-in families are VectorCraft's four, nothing counts as installed without font files (unit); `bundled` names only listed families and agrees with the answer for one family (E2E) |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |
| `list_fonts` on this Mac | 379 families; `bundled`: Inter, Source Sans 3, Source Serif 4. JetBrains Mono is not marked because it is installed in `~/Library/Fonts`; Helvetica Neue and Hiragino Sans are not marked |

### Next steps

1. Check from Claude Code in a new conversation, with real `.ai` and PDF files (including whether the AI avoids the `bundled` fonts)

## 2026-10-19 Telling the AI to close working sessions

- `src/tools.rs`: the server description and the `session_close` description now tell the AI to call `session_close` when the work is done, and only once the user has the files they need, since closing discards the documents, exports and uploads and makes the download URLs stop working. Without this, working sessions mostly ended by idle disposal (30 minutes) and counted toward the limit of 8 until then (found in the review of concurrency and sessions above).
- `cargo test --offline --locked`: all 64 passed (46 unit, 18 E2E). `cargo clippy` / `cargo fmt --check`: no warnings / no changes.
- Not yet verified: whether the AI follows it (part of the check from Claude Code).

## 2026-10-19 A server-wide limit on the jobs running at once

### Policy

From the review of concurrency and sessions above: there was no server-wide limit on heavy work, so many working sessions exporting at once could take every core. The project owner chose to make the limit a setting. Every job counts, light ones included (they finish quickly, and telling heavy work apart inside VectorCraft's generic tools would be unreliable). The default follows the CPU cores. The wait for a slot counts toward the time limit of the call, as the queue wait already does. Design policy section 5.3.

### What was done

- `src/engine_host.rs`: `RunSlots`, shared by every working session's executor. A session's thread takes a slot before running a job and gives it back when the job is done; while all slots are taken, it waits, checking every 50 ms whether the caller gave up or ran out of time, and then doesn't run the job.
- `src/config.rs`: `--max-running` (`ARTSERVER_MAX_RUNNING`). The default is the CPU cores ÷ (rendering threads + 1), at least 1, because an export uses its session's thread and `--render-threads` rendering threads. `src/session.rs` and `src/lib.rs` pass the slots to the executors; `src/main.rs` logs the value at startup.
- README (English and Japanese) settings table, and design policy section 5.3.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 68 passed (50 unit, 18 E2E). New unit tests: a slot is waited for and handed over, a cancelled job stops waiting, two sessions share one slot (the second waits, a cancelled one never runs), and the setting and its default |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |
| Startup on this Mac (8 cores) | `max_running=2` in the log (8 ÷ 3) |

## 2026-10-19 The queue length as a setting

- `src/config.rs`: `--queue-depth` (`ARTSERVER_QUEUE_DEPTH`, default 8): the requests one working session can have waiting in its queue; more are refused as busy. It was fixed at 8 before (found in the review of concurrency and sessions above).
- New unit test: with a queue of one, while the session's thread waits for a slot, the second request waits in the queue and the third is refused as busy (the slot is held by the test, so the timing doesn't depend on how long the engine takes; passed 10 runs in a row). The config test covers the default and the value.
- README (English and Japanese) settings table, and design policy section 5.1.
- `cargo test --offline --locked`: all 69 passed (51 unit, 18 E2E). `cargo clippy` / `cargo fmt --check`: no warnings / no changes.

## 2026-10-19 Opening the first batch of document commands

### Inventory

Read every `cmd!` declaration in VectorCraft's engine (`crates/engine/src`) with a script: 763 commands, all with distinct ids, 159 of them read only (`query`). All 75 allowlisted commands were among them. By the categories of design policy section 4.7: "opened step by step" 558 (69 open, 43 of the rest read only), "not opened" 106, "decide later" 48, ArtServer's tools 4, and 47 in namespaces the section doesn't classify yet (`document`, `color`, `eyedropper`, `image`, `importMatches`, `magicWand`, `node`, `shaper`, `slice`). The full list went to `~/Desktop/artserver-output/vectorcraft-commands.csv` for the project owner. (Earlier notes said about 160 read-only commands could be opened early; that was all categories together.)

### Policy

The project owner chose a first batch: the read-only commands of "opened step by step", plus artboards, transparency, gradients, appearance, swatches, symbols, and clipping masks, compound paths and blends. Each of the 131 candidates' parameter descriptions was read. 11 were left out: `artboard.copy` and `artboard.cut` (useful only with paste, part of the clipboard commands left for later), `graphicStyle.libraries` and `graphicStyle.library` (the user library folder), `perspective.presets.*` (file paths) and `perspective.widget.options` (screen only; perspective is for a later batch), and `transparency.viewOpacityMask` (screen only). The preferences some commands set (`appearance.setNewArtBasic`, `graphicStyle.setOptions`, the new-mask toggles) live in the engine's `Session` (`s.prefs`, `s.menu`), so they stay within one working session. `prefs.set` itself stays closed: applying preferences also sets process-wide state (the user font folders, hyphenation exceptions and rendering threads; `crates/engine/src/cmd/prefscmds.rs`).

### What was done

- `src/policy.rs`: 120 commands added to the allowlist, grouped with comments; 195 in all. `dataset.export` is open only as data (a string `path` is refused like every path).
- Tests: the left-out commands are refused, and `dataset.export` with a path is refused (unit); one command of each group runs through `command_run` as the AI runs them: a new artboard and its properties, opacity 50% (read back with `transparency.info`), an added fill, a new swatch listed by `swatch.list`, a symbol made and placed, a blend, a compound path, `guide.list` and `graphicStyle.list`; the left-out ones answer "not allowed" (E2E). The existing test checks that every allowlisted command exists in the engine.
- Design policy section 4.7 and chapter 11.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 70 passed (51 unit, 19 E2E) |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

## 2026-10-19 Opening the second batch of document commands

### Policy

The project owner wants as many commands open as possible, in batches: second, the rest of "opened step by step"; third, the 47 unclassified; fourth, the 48 "decided individually later". For the second batch, the parameter descriptions of all 369 remaining commands were read, and four points were checked in VectorCraft's code:

| Point | Finding |
|---|---|
| Copy and paste (`edit.copy`, `edit.paste*`, `artboard.copy`/`cut`) | The clipboard is a field of the engine's `Session`, and the engine depends on no system clipboard library, so it stays within one working session |
| `perspective.draw` runs another command | The engine accepts only `shape.*` commands (`distortcmds.rs:1241`), which only draw |
| `object.rasterize` could make a huge image | The engine refuses results over 64 million pixels or 65,535 pixels on a side (`menucmds.rs:438`) |
| `colorTheme.save` and `recolor.apply` mention libraries | Themes are kept in the session's preferences; `recolor.apply` only snaps colours to a swatch library, and the engine can't read files outside its empty folder |

357 were opened and 12 left closed: `text.rescanFonts` (rescans the system fonts for the whole process), four graphic style library commands (the user library folder), and seven that only change the screen or the tool (`transparency.viewOpacityMask`, `perspective.widget.options`, `perspective.grid.show`/`rulers`/`lock`/`lockStation`, `object.intertwine.edit`). `dataset.import` and `perspective.presets.import`/`export` work only with data, since the path check refuses a string path.

### What was done

- `src/policy.rs`: the 357 commands, generated from the inventory and grouped by namespace with the reasons for what stays closed; the allowlist has 552.
- Tests: the 12 closed ones are refused, and the four data-only commands are refused with a path and allowed as data (unit). A new E2E test runs, through `command_run`: find and replace, copy and paste, selecting the same fill colour, reversing a path, offsetting a path, an arc envelope, a radial repeat, a spiral, duplicating a layer, saving and exporting perspective presets as data (a file path is refused), and checks that four of the closed ones answer "not allowed". The first batch's E2E test no longer expects `artboard.copy` and `perspective.presets.export` to be refused.
- Design policy section 4.7 and chapter 11.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 71 passed (51 unit, 20 E2E). The first run failed in the new E2E test because there were no saved presets to export (an error in the test); saving one first fixed it |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

## 2026-10-19 Opening the third batch: the unclassified namespaces

### Policy

The 47 commands of the namespaces design policy section 4.7 didn't classify (`color`, `document`, `eyedropper`, `image`, `importMatches`, `magicWand`, `node`, `shaper`, `slice`) were read in full; 2 of them (`document.inspect`, `document.node`) were already open. The project owner agreed to open 23 and leave 22 closed:

| Left closed | Why |
|---|---|
| The exports and saves (15): `document.exportPdf`, `exportEps`, `exportDxf`, `exportForOffice`, `exportForScreens`, `exportForWeb` (and its preview), `exportSelection`, `document.save`, `document.serialize`, the export presets and settings, `document.pdfSettings` | Exports belong to `export_document` (section 4.7); without a path these return the file as Base64 in the reply, which floods the AI's conversation |
| `document.pdfInfo`, `document.dxfInfo` | They read a file given as data in the arguments; files come in through uploads |
| `document.formats` | It lists formats this server doesn't accept |
| `document.json` | The whole document model, which embedded images can make very large; `document.inspect` and `document.node` cover it |
| `importMatches.*` (3) | For importing other apps' shortcut sets, which stay closed |

Opened: `color.convert`, `gamutCheck`, `harmony`, `plates`; `document.activate` (a working session can now switch between its documents), `document.find`, `document.info` (its fontDetails list each font's file on the server, accepted for users within one organization), `document.setup`, `setUnits`, the ruler origin commands, `rasterEffectsSettings`; `eyedropper.setOptions`, `magicWand.options`/`set`; `image.info`, `node.move`, `shaper.*` (4), `slice.list`.

### What was done

- `src/policy.rs`: the 23 commands, with the reasons for what stays closed; the allowlist has 575.
- Tests: the 22 closed ones are refused (unit). A new E2E test opens two documents and switches back to the first with `document.activate` (`doc_inspect` then shows its 300 pt artboard), converts a colour to CMYK, sets the bleed, finds a rectangle, sets the Magic Wand, moves a row with `node.move`, lists slices, and checks that five of the closed ones answer "not allowed".
- Design policy section 4.7 and chapter 11.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 72 passed (51 unit, 21 E2E). The first run failed at `node.move`, which the test called without `parent` (that means the top level, where only layers can go); passing the layer fixed it |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Next steps

1. The fourth batch: the 48 "decided individually later" commands
2. Add to `export_document` what the closed exports offer (PDF/X and other PDF options, printer's marks, bleed, exporting the selection, EPS, DXF), and `document.pdfInfo` as a tool that takes an upload
3. Check from Claude Code in a new conversation

## 2026-10-19 Opening the fourth batch: the commands decided individually

### Policy

The 48 "decided individually later" commands of design policy section 4.7 (`assets`, `clipboard`, `css`, `flattener`, `imageTrace`, `pdf.preset`, `svgInteractivity`, `webExport`) were read in full, and three points were checked in the engine's code: Image Trace scales down images over 64 megapixels and caps the anchors it makes; its `library` parameter looks up only the built-in swatch libraries and those loaded into the working session (none, while `swatch.library.*` is closed), so nothing is read from disk; `css.selection` only names the pictures of rasterized art. The project owner agreed to open 19 and leave 29 closed:

| Left closed | Why |
|---|---|
| `clipboard.importPdf`, `importImage`, `importSvg`, `importEps`, `importEmf` | They read a file given as data in the arguments; files come in through uploads, which don't accept EPS, EMF, TIFF or SVGZ |
| `clipboard.exportPdf`, `exportPng`, `exportSvg`, `css.export` | They put an export in the reply (PNG up to 64 times); exports belong to `export_document` |
| `clipboard.flavours`, `imageTrace.setView` | The formats handed to the system clipboard, and the screen only |
| `svgInteractivity.setEvent`, `addFile`, `removeFile` | They write JavaScript into exported SVG, which runs when a user opens the file in a browser; an AI led on by a malicious instruction could plant a script (`addFile`/`removeFile` take a file string the path check refuses anyway) |
| `assets.*` (6), `pdf.preset.*` (5), `webExport.*` (4) | The setup of exports that stay closed (Asset Export, the detailed PDF options, Save for Web); of no use until `export_document` takes those features, and opened with them |

Opened: `imageTrace.make`, `makeAndExpand`, `expand`, `release`, `presets` (an image placed through an upload can be traced into paths); `flattener.presets.list`/`save`/`delete`/`import`/`export` (the working session's preferences, as data only) and `flattener.preview`; `css.selection`/`generate`; `clipboard.conflicts`/`importText`/`exportText`; `svgInteractivity.info`/`removeEvent`/`clearEvents` (the event scripts an imported SVG brings can be read and removed).

### What was done

- `src/policy.rs`: the 19 commands, with the reasons for what stays closed; the allowlist has 594.
- Tests: the 29 closed ones are refused, and the flattener presets refuse a path but work as data (unit). A new E2E test imports SVG with an `onclick` script, reads it with `svgInteractivity.info` and removes it with `clearEvents` (the exported SVG no longer has it), gets a rectangle's CSS, pastes text through `clipboard.importText`, saves and exports a flattener preset (a path is refused), previews flattening, uploads and places a PNG and traces and expands it with `imageTrace.make`/`expand`, and checks that eight of the closed ones answer "not allowed".
- Design policy section 4.7 and chapter 11.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 73 passed (51 unit, 22 E2E). The first run failed in the test itself, which read `document.find`'s result under the wrong key; it now finds the rectangle by its SVG id |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Next steps

1. Add to `export_document` what the closed exports offer (PDF/X and other PDF options, printer's marks, bleed, exporting the selection, EPS, DXF), opening `pdf.preset.*` with them, and `document.pdfInfo` as a tool that takes an upload
2. Check from Claude Code in a new conversation

## 2026-10-19 Not extending export_document for now

### Policy

A plan to extend `export_document` was drafted: jpg, eps and dxf; choosing artboards, the selection and the crop; the main PDF options (presets, PDF/X, compatibility, bleed, printer's marks, outlined text) with `pdf.preset.*` opened; a download URL per file when an export writes several; and `inspect_upload` built on `document.pdfInfo`. The engine's `document.export` already takes all of these, so no closed command would have to be opened for them.

The project owner judged these not much needed by the server, and the extension is not made for now (design policy section 4.7):

- ArtServer is for having an AI make art within an organization; finishing files for print is a designer's work in Illustrator, which the `.ai` and PDF exports already serve. EPS and DXF have few uses.
- Open commands cover the common needs: `artboard.reorder` to export another artboard as PNG, `artboard.fitToSelection` to export only some art, `document.setup` for the bleed.
- Every option added to a tool is sent to the AI with its description on every call, costing context and giving it more to choose wrongly from.

The closed exports and their setup stay closed; what real use shows to be missing is added then, and only that.

### What was done

- Design policy section 4.7 and chapter 11 (the command opening is done; the extension is not made for now).

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Note what turns out to be missing

## 2026-10-19 Not working on CJK fonts on Linux for now

The project owner decided not to work on CJK fonts (such as Japanese) on Linux for now (design policy section 7.3): Linux is expected to have few users. An operator can already provide them, by installing them in the server's OS or with `--font-dirs`; embedding fonts in the build is not done. Revisited when users on Linux appear.

- Design policy section 7.3, chapter 11 (Phase 2's remaining work is now the verification with real files) and section 13.2 #5.

## 2026-10-19 The time limit counts from when a request starts

### Policy

The time limit of a call (`--call-timeout-secs`, default 60) counted from the moment the tool was called. It so included the wait behind the working session's earlier requests and for a free slot of `--max-running`: a request could run out of time without starting, or start with seconds left and be stopped partway, and the AI got the same "timed out" message either way, so it couldn't tell whether the document had changed.

Of three options (A: separate the wait from the run, with the same length for both; B: as A, with a setting of its own for the wait; C: only separate the messages), the project owner chose A. The settings stay as they are; a call can take up to twice the time limit before it answers.

### What was done

- `src/engine_host.rs`: the time limits moved from the tools into the executor. `submit` waits for the job to start, up to the time limit; once it starts, it waits for the result, up to the time limit again. A job that doesn't start in time is not run, and the AI is told "the server stayed busy for 60 s, so the request was not started; nothing was changed. Retry later"; one that runs past the limit gets "timed out after 60 s; the operation was cancelled" as before. Whether the job started or its caller stopped waiting is settled once (`Start`, a `OnceLock`): the executor's thread claims it after taking a slot, the caller when it stops waiting, and whichever comes first wins, so a job is never run after its caller was told it wasn't.
- `src/tools.rs`: the tools keep only the client's cancellation. `src/lib.rs`, `src/config.rs`: the time limit goes to the executor with the other engine limits.
- Tests (unit): a job that can't start in time is refused and never runs (with one document allowed, a document can still be made afterwards); with an executor the test plays itself, a job that waits 250 ms and runs 250 ms under a 400 ms limit succeeds, one that runs past the limit is asked to stop, and an executor that comes to a job after its caller stopped waiting can't start it.
- README (both languages) and design policy sections 5.1 and 5.3.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 77 passed (55 unit, 22 E2E). A first test, a real export after a long wait for a slot, would have passed under the old limit too (the export takes milliseconds), so it was replaced with the played executor |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Note what turns out to be missing

## 2026-10-19 Bringing architecture.md up to date

`docs/architecture.md` is the Phase 0 investigation record. Its findings are kept as they were, and what was verified or decided later is added after "→" with its date: the nine open issues of chapter 6 (all settled), Rust installed, the license check, the build without `[patch.crates-io]` (not tried; the patch is copied), the use of `vectorcraft-mcp`'s tool part, and the VectorCraft commit now referenced.

- The build size was measured for the first time: `target/` is 11 GB (`du -sh`), against "a few GB" expected in Phase 0. It holds only debug builds, made over and over with tests and clippy; a clean build and a release build were not measured.

## 2026-10-19 A test checks that the PDF backend is the fixed version

### Policy

Design policy chapter 8 said that CI checks that the PDF backend is the fixed version, but CI only runs `cargo build --locked`, and nothing checked it. The fixed versions come from craft-libs through `[patch.crates-io]` in `Cargo.toml`, since Cargo doesn't carry VectorCraft's over. If that stops applying, say after VectorCraft moves to another craft-libs revision, Cargo only warns and takes the crates.io versions, which lack the limits on broken PDFs (nesting depth, decode limits, the page tree's work budget, no partial documents). VectorCraft's code was read on this: craft-pdf refuses to build with an unfixed krilla (the writer; `crates/pdf/src/write.rs:12` in craft-libs `ca50d63` reads a constant only the fixed krilla has), but nothing stops an unfixed reader (hayro-syntax, hayro-interpret, hayro-jbig2). VectorCraft checks this with `cargo xtask pdf-deps`.

Of three options (A: correct the design policy and check `Cargo.lock` by hand when updating VectorCraft; B: a test; C: a step in CI), the project owner chose B. Updating VectorCraft always goes through the tests, and the other checks of a VectorCraft update are tests too. The test compares with the revision craft-pdf comes from, not with a revision written in the test, so it needs no change when VectorCraft is updated.

### What was done

- `tests/pdf_backend.rs` (new): reads `Cargo.lock` and checks that craft-pdf comes from craft-libs and that krilla, hayro-syntax, hayro-interpret and hayro-jbig2 each resolve once, from the same source. A second test feeds it made-up lockfiles: each crate from crates.io, from another revision, twice, or missing, and craft-pdf from crates.io, are all refused. No dependency was added.
- Design policy chapter 8, README (both languages), and the Phase 0 recommendation in `docs/architecture.md` section 4.5.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 79 passed (55 unit, 22 E2E, 2 for the PDF backend) |
| The test against changed copies of `Cargo.lock` (hayro-syntax from crates.io; krilla from another craft-libs revision) | Both failed, naming the crate and the source found. The test was then put back to read `Cargo.lock` |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Note what turns out to be missing

## 2026-10-19 An E2E test of older MCP clients

### Policy

Design policy section 4.4 says that clients of the versions before 2026-07-28 (2025-06-18 and 2025-11-25, which start with `initialize` and keep `Mcp-Session-Id` if the server issues one) are supported, and section 13.2 #1 listed this as not yet verified. rmcp 3.5.1's code was read on how it serves them with `with_legacy_session_mode(false)` (`src/transport/streamable_http_server/tower.rs`): every request takes the stateless path; `initialize` answers with the version asked for when the server supports it (`negotiate_protocol_version`); no session ID is issued; notifications get 202; an `MCP-Protocol-Version` header must name a known version (none means 2025-03-26); GET gets 405. The test sends the exchange by hand, so it doesn't rest on rmcp's client, the same SDK as the server.

Reading this showed that rmcp's client, which the other E2E tests use, also starts with `initialize` (`ServiceExt::serve` keeps the legacy lifecycle): it asks for 2026-07-28, which has no `initialize`, and the server settles on 2025-11-25 (checked with a throwaway test). So 2025-11-25 was already exercised through rmcp's client, and the version no test covers is 2026-07-28 (`server/discover` and per-request metadata).

### What was done

- `tests/e2e.rs`: `older_clients_work_without_protocol_sessions`, for 2025-06-18 and 2025-11-25: `initialize` (the version comes back as asked, the server name, the tools capability), `notifications/initialized` (202), `tools/list` (the 25 tools, in one page), and tool calls each in a request of their own: `session_create`, `document_new`, `draw_shape`, `export_document` (the SVG has the rectangle's colour) and `session_close`. Every answer is plain JSON with no `Mcp-Session-Id`, and GET `/mcp` gets 405. The helper `rpc` sends one request and checks the form of the answer.
- Design policy sections 4.4 and 13.2 #1.

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 80 passed (55 unit, 23 E2E, 2 for the PDF backend) |
| The new test against a server with `with_legacy_session_mode(true)` (changed for the run, then put back) | Failed at the check that no session ID is issued |
| A throwaway test printing the version rmcp's client settles on (deleted) | Asked for 2026-07-28, settled on 2025-11-25 |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes, after `cargo fmt` reflowed the new test |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Note what turns out to be missing
2. Not decided: a test of the 2026-07-28 version (`server/discover` and per-request metadata), with rmcp's client in its discover mode (`ClientLifecycleMode::Discover`) or by hand

## 2026-10-19 Not supporting Docker

The project owner decided that ArtServer doesn't support Docker: no Dockerfile or container image is provided, and Docker is no longer part of Phase 3. Process isolation (design policy chapter 12) doesn't depend on it, since isolation by OS process and Docker containers are different things (section 12.1).

- Design policy chapter 11 (Phase 3) and sections 12.1 and 12.6; `docs/DEVELOPMENT_PLAN.md` sections 2 and 5 (the decision added after "→"). The external review `docs/ARTSERVER_PROCESS_ISOLATION_REVIEW.md` is left as written.

## 2026-10-19 Not switching color settings per job for now

The project owner decided that switching color settings per job (design policy section 13.2 #8; for example a Japan Color profile for one print job and another for the next) waits; it was listed for Phase 2. The engine keeps one set of color settings for the whole process (`crates/color/src/cms/mod.rs:892`), and even `edit.assignProfile` on one document replaces it (`crates/engine/src/cmd/colormgmt.rs:264`), so the commands stay closed and every working session uses the defaults: RGB sRGB and CMYK "VectorCraft Generic CMYK (SWOP-like)", the engine's own model. VectorCraft has no Japan Color built in, and ICC profiles can't be loaded (`color.loadProfile` is closed). Revisited when print work needs CMYK conversion per printing condition on the server, which would bring process isolation forward (section 12.4).

- Design policy section 13.2 #8.

## 2026-10-19 Not returning exports as resource links for now

The project owner decided that returning an export's download URL as an MCP resource link (design policy section 13.2 #11; a `resource_link` block in the tool result, which tells the client app that it is a file) waits; it was listed for Phase 2. Today the URL is in the tool's JSON result (`src/tools.rs`, `deposit`), and with Claude Code the AI saves the file with curl (verified 2026-10-18). Claude Code's MCP documentation and changelog were searched, and nothing was found on how it handles a resource link: whether it shows the model the URI, fetches the file itself, or shows the user a link. The MCP specification lets a client fetch one with `resources/read`, which ArtServer doesn't implement. A resource link might help clients that can't run curl; it would be tried when such a client is needed.

- Design policy sections 4.6 and 13.2 #11.

## 2026-10-19 Counting the commands at runtime, and opening the text styles

### Policy

Design policy section 13.2 #12 listed as not yet verified the count of the engine's commands, about 760, counted from the source. The engine lists its commands in `vectorcraft_engine::command_specs()`, and a throwaway test (deleted) counted 779 there, 161 of them read only, in 62 namespaces, against the 763, 159 and 60 of the inventory behind the four batches. The 16 missing are the character and paragraph styles (`charStyle.*` and `paraStyle.*`: `list`, `new`, `apply`, `redefine`, `setAttrs`, `duplicate`, `rename`, `delete`): `crates/engine/src/cmd/textstyles.rs` builds their ids with `concat!` in a macro of its own, and its comment says why ("the `cmd!` macro wants literals"), so reading the `cmd!` declarations didn't find them. They were closed, as everything off the allowlist is, but had never been classified. All 594 allowlisted ids exist at runtime.

Their code was read: the styles are kept in the document (`char_styles` / `para_styles` of `Document`), they take the attributes `text.setStyle` / `text.setFormat` take (both open) and refuse unknown ones, and they touch no files and no process-wide state; the two `FontDb::global().add_font` calls in the file are in its tests. The project owner agreed to open all 16. Illustrator reads only the PDF part of an `.ai`, so the styles most likely don't show in its Styles panels (not tried).

### What was done

- `src/policy.rs`: the 16 commands, with why the inventory missed them; the allowlist has 610.
- `tests/e2e.rs`: `text_styles_work_through_command_run`, for both kinds: a style is made, applied to a text, changed with `setAttrs` and taken from the text with `redefine`, duplicated, renamed and deleted; `list` shows it in use with the new attribute and without the deleted copy, and an unknown attribute is refused. The exported SVG has the character style's size (30, against the text's own 12).
- Design policy section 4.7, chapter 11 and section 13.2 #12.

### Commands run and results

| Command | Result |
|---|---|
| A throwaway test counting `command_specs()` and comparing the ids with the `cmd!` declarations (deleted) | 779 at runtime, 763 declared with `cmd!`; the 16 others are `charStyle.*` and `paraStyle.*`; no declared id is missing at runtime |
| `cargo test --offline --locked` | All 81 passed (55 unit, 24 E2E, 2 for the PDF backend) |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes, after `cargo fmt` reflowed the new test |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Note what turns out to be missing
2. Not decided: a test of the 2026-07-28 version (`server/discover` and per-request metadata)

## 2026-10-19 Upstream fixed the Japanese font weights in `main`

The issue ArtServer reported, [storytold/vectorcraft#2873](https://github.com/storytold/vectorcraft/issues/2873) (the weights W0–W9 of Japanese fonts don't become SVG `font-weight`), was closed when [PR #2896](https://github.com/storytold/vectorcraft/pull/2896) was merged into upstream `main` on 2026-10-18 at 12:20 UTC, after the v0.13.1 release ArtServer pins (04:36 UTC). It is not in a release yet: the latest is still v0.13.1, and `main` (`a466625`) is 207 commits ahead of it with the same version number. ArtServer follows releases (design policy chapter 8), so `vendor/vectorcraft-svg` stays until the first release that includes the fix.

The fix (`eec304d`) is the root fix the report suggested: `style_weight` in `vectorcraft-text` reads W0–W9 as the digit × 100, at least 100, the same weights as ArtServer's patch, so SVG output should not change when the patch is removed. Unlike the patch, it also changes font selection: when no face has the exact style name, the engine takes the nearest weight by `style_weight` (`crates/text/src/fontdb.rs:2250` at v0.13.1), which now knows the W weights. That is checked when moving to that release.

- `vendor/README.md` and `vendor/README.ja.md`; design policy chapter 8.

## 2026-10-21 Measuring what one ArtServer process costs

### Policy

The project owner asked whether process isolation (design policy chapter 12) is worth having for a server that keeps running when one job fails, and agreed to decide after measuring what one process costs and after the check with real files from other apps. One process per session is the first candidate (section 12.3), and section 12.5 named the font initialization cost as a concern. The measurement was made from outside: scripts kept outside the repository started the release build and called it over HTTP, with the MCP requests of the README's curl example (`MCP-Protocol-Version: 2025-06-18`). Nothing in the repository was changed.

### Environment

| Item | Details |
|---|---|
| Machine | Apple M3, 8 cores, 24 GB of memory, macOS 26.7.1 |
| Build | `target/release/artserver` at `8966b51`, default settings |
| Fonts | 432 font files in the folders VectorCraft scans (`/System/Library/Fonts` 370, `/System/Library/AssetsV2/com_apple_MobileAsset_Font8` 59, `~/Library/Fonts` 3, `/Library/Fonts` none); `list_fonts` lists 379 families |
| Memory figures | RSS from `ps`, and the maximum RSS and peak memory footprint from `/usr/bin/time -l` |

### Results

Time, in three runs (the first with the disk cache cold):

| Item | Result |
|---|---|
| From starting the process to `/healthz` answering | 23 ms, then 6 ms and 6 ms |
| From starting the process to the first `list_fonts` answering. The font scan starts in the background at startup (`src/lib.rs:139`), and the first lookup waits for it | 161 ms, then 39 ms and 40 ms |
| A second `list_fonts` | 1 ms |
| A document with 20 ellipses and one Japanese text (Hiragino Sans) | 96 ms, then 13 ms and 13 ms |
| Exporting it as PNG / PDF | About 20 ms / 2–4 ms |

Memory of one session, step by step (RSS, MiB; putting the three fonts in the other order changed them little):

| Step | Increase | Total |
|---|---|---|
| Started, with one session | | 18.1 |
| `list_fonts` | +2.1 | 20.2 |
| `document_new` and 20 ellipses | +1.8 | 22.0 |
| Text in Inter (built in) | +0.9 | 22.9 |
| Text in Helvetica Neue | +4.4 | 27.3 |
| Text in Hiragino Sans | +57.0 | 84.3 |
| The first rendering (`render_preview`) | +74.3 | 158.6 |
| Two PNG exports | +1.6 | 160.2 |
| PDF export | +14.7 | 174.9 |
| SVG export, `session_close` | +0.4 | 175.3 |

- The first rendering adds about 74 MiB without any text too (a run with the ellipses only: +73.8 MiB, 101 MiB in all after the exports). What it holds was not investigated.
- Hiragino Sans adds the size of its ten files, W0 to W9 (56.5 MiB): the engine reads every installed file of a family into memory the first time the family is used (`load_family_files`, `crates/text/src/fontdb.rs:2118`; files are read with `std::fs::read`, `:1021`). Each further family used adds its files likewise.
- In one process, sessions share the fonts and the rendering caches: seven more sessions doing the same work (a document with ellipses and Japanese text) added 0.15 MiB each. Eight such sessions: 161 MiB at most (RSS), peak memory footprint 147 MiB. The footprint is close to the RSS, so this memory is the process's own, not file pages other processes could share. The RSS didn't go down after `session_close`.

What this means for process isolation:

- Starting a process and scanning the fonts cost tens of milliseconds on this Mac, so the font initialization cost section 12.5 worried about is small here. A machine with many more fonts, Linux and Windows were not measured.
- Memory is the cost. With one process per session, each process pays the fonts and the rendering caches itself: about 100 MiB once it renders, about 160–175 MiB with Japanese text and a PDF export. Eight sessions would take about 1.3 GB, against about 160 MiB in one process today.
- The document was small. The memory of large documents read from real files grows the same way in both forms.

### What was done

- Design policy section 12.5: the measured cost of starting a process, the font scan and memory per process. Section 12.3: the table's costs of each isolation unit now rest on memory, not on the startup cost.

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --release --offline --locked` | Built in 3 min 47 s |
| A script measuring startup, the font scan, the document, the exports and eight sessions (three runs) | The figures above |
| A script printing the RSS after each step (the three fonts in two orders, and once without text) | The figures above |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`): opening and placing, through uploads, real files from other apps (`.ai` files saved by Illustrator and PDFs from other apps; ArtServer's own `.ai` and PDF exports were already checked in Illustrator), whether the AI finds and uses the opened commands, prefers installed fonts to the `bundled` ones and calls `session_close`, and the MCP protocol version it uses. Also note whether reading a file makes the server crash or hang, how long it takes and the most memory it uses. Note what turns out to be missing
2. Not decided: process isolation, after step 1. Discussed: a startup option choosing between today's threads and worker processes, with today's form as the default
3. Not decided: a test of the 2026-07-28 version (`server/discover` and per-request metadata)

## 2026-10-21 Endurance test with hostile files

### Policy

To see how close the current form (one process, a thread per working session) comes to the crashes and hangs process isolation guards against (design policy sections 12.1 and 12.5), hostile files were sent through uploads, as an AI or a person could send them. Each file went through `upload_create`, a PUT, `open_upload`, and when it opened, `render_preview` and a PNG export; the steps stop at the first that fails. After each file, another working session made a document, drew a rectangle and exported SVG, to see whether the server still served others. A watchdog in the script killed the server when its RSS went over 4 GiB (8 GiB in the follow-up), so the Mac wouldn't start swapping; that counts as running out of memory. The scripts and files were kept outside the repository, and nothing in it was changed.

### Environment

| Item | Details |
|---|---|
| Machine | As in the entry before (Apple M3, 8 cores, 24 GB, macOS 26.7.1) |
| Build | `target/release/artserver` of `8966b51` (the later commits changed documents only), default settings: a call's time limit 60 s, `--max-running` 2, upload limit 64 MiB |
| Memory figures | RSS sampled every 50 ms, so short peaks may be higher. The server keeps the memory a file took (see below), so an increase is counted from the RSS before the file |

### Results

No file crashed or hung the server, and the server log has no panic. After every file the other session's job finished at once, so no run slot was left held either.

Refused by VectorCraft's limits:

| File | Size | Answer of `open_upload` |
|---|---|---|
| SVG with 100,000 nested groups | 700 KB | "the SVG's elements are nested more than 256 deep" |
| SVG with entities expanding to 10^9 words (billion laughs) | 886 B | "a possible entity reference loop is detected" |
| SVG whose `<use>` elements fan out to 10^9 rectangles / refer to each other in a cycle | 3 KB / 207 B | "SVG data parsing failed cause nodes limit reached" |
| SVG with 1,000,000 rectangles | 44 MB | The same nodes limit, after 0.9 s and +1.2 GB. A large SVG made in good faith would be refused too |
| PDF whose content stream inflates to about 1 GB (80 million rectangles) | 2 MB | "a stream in it would decode to more than 256 MB", after 0.5 s and +0.6 GB |
| PDF with an image claiming 40,000 × 40,000 RGB (4.8 GB decoded) | 4.7 MB | The same 256 MB limit, after 0.7 s; the peak was 1.9–3.2 GB above the RSS before |
| PDF whose Form XObjects draw each other 16 times over 8 levels (16^8 draws) | 5 KB | "PDF content is incomplete or exceeds the reader's limits", after 9.4 s |
| PDF with 200,000 nested arrays / 2 MB of random bytes after the header | 400 KB / 2 MB | "PDF parser rejected the document: Invalid" |
| PNG claiming 2^31 × 2^31 pixels | 69 B | "Memory limit exceeded" |
| `.vectorcraft` unpacking to 1 GB | 1 MB | "the compressed file unpacks to more than VectorCraft reads (1024 MB of document, 1024 MB per image)", after 0.5 s and +0.9 GB |
| `.vectorcraft` with 100,000 nested JSON arrays | 200 KB | "missing field `format`": the file lacked a required field, so how far the nesting goes in a complete file was not tried; reading the nesting itself did no harm |

Opened, with the limits applying later:

| File | Result |
|---|---|
| PNG of 60,000 × 60,000 pixels (zeros; 437 KB) / JPEG claiming 65,000 × 65,000 | Opened with the warning "an image of … pixels is too large to draw"; the preview worked; the PNG export was refused: "raster exports are limited to 32768 pixels per side and 268 megapixels" |
| SVG of 1,000,000 × 1,000,000 points with a blur of 100,000 | Opened; the preview was refused: "artboard is too large for a bounded preview" (the export was not tried after that) |
| PDF of 20,000 pages | Opened in 0.6 s, one artboard a page (+130 MiB); preview and export worked |
| PDF with a Form XObject that draws itself / a page tree that contains itself and claims 10^9 pages | Opened, previewed and exported normally |
| SVG filling 2,000 × 2,000 points with a pattern of 0.001-point tiles | Previewed in 0.07 s, exported in 0.13 s |

Memory is the weak point:

- **A refused file can still take gigabytes before it is refused**, as the table shows: the 4.7 MB PDF with the image up to 3.2 GB, the 1 MB `.vectorcraft` 0.9 GB, the 44 MB SVG 1.2 GB. These are small files, so the upload limit (64 MiB) doesn't stop them.
- **A file nothing refuses can take as much**: an SVG with one stroked path of 2,000,000 segments (17.5 MB) opened in 0.3 s and took 2.8 GB to preview and export (2.1 s and 2.2 s), on a fresh server. Memory grows with the segments: 500,000 took 830 MB.
- **The memory a file took stays with the process.** After the PDF with the image, on a fresh server, the RSS stayed at 2.2 GB and was the same 20 seconds later; `vmmap` put 1.8 GB of it in `MALLOC_REALLOC (empty)` and 0.3 GB in `MALLOC_LARGE (empty)`: freed memory that macOS's allocator keeps for reuse. It is reused, not leaked, but the server stays at the highest peak it has reached.
- In the run over all the files, the memory kept from earlier files (3.0 GB) and the 2,000,000-segment path's preview together went over the 4 GiB watchdog, which killed the server. This Mac has the memory to finish it, and on its own the file finishes; on a server with 2–4 GB, it would end the whole process and every working session.

What this means for process isolation:

- VectorCraft's own limits already stop the crashes and hangs tried here.
- Memory is what one process can't bound: a single upload can take gigabytes, and the process keeps them. A worker process could be given a memory limit and stopped alone, and its memory goes back to the system when it ends.

Not tried: EPS (uploads don't take it), real `.ai` files (step 1 of the next steps), Linux and Windows, and two such files at once (with two run slots their peaks can add up).

### Commands run and results

| Command | Result |
|---|---|
| A script writing the 21 hostile files | 69 B to 44 MB each |
| A script sending each file through uploads to one server, with the other session's job after each | No crash or hang; the server was killed once by the 4 GiB watchdog, at the 2,000,000-segment path |
| Follow-ups: the paths of 100,000 to 2,000,000 segments (8 GiB watchdog, also each on a fresh server), the image files' warnings, and `vmmap -summary` after the bombs | The figures above |

### Next steps

1. Check from Claude Code in a new conversation (`RUST_LOG=debug`), as in the entry before, including the time and the most memory real files take
2. Not decided: process isolation, after step 1. The test points to memory: a limit per worker, and memory returned when a worker ends
3. Not decided: a test of the 2026-07-28 version (`server/discover` and per-request metadata)

## 2026-10-21 A shorter Linux CI

### Policy

The project owner asked for the Linux build on GitHub Actions to take less time, after asking ChatGPT, which suggested three changes: `cargo check --locked` on ordinary pushes, `cargo build --locked` when needed, and a lower optimization level for CI only. The runs and their logs were read first:

- A run took 6 to 8 minutes: 45 s restoring the cache and about 6 minutes building. Of the 42 commits since 2026-10-18, 20 changed only documents, and each still built for 6 minutes.
- Even with the cache, every run compiled `vectorcraft-svg`, `vectorcraft-engine`, `vectorcraft-mcp` and `artserver` (run 39547554230). Swatinem/rust-cache doesn't keep crates that live in the repository, and `vendor/vectorcraft-svg` is one, so the engine that depends on it is compiled again each time. `vendor/vectorcraft-svg` goes away with the first VectorCraft release that has the #2873 fix (design policy chapter 8), so this is left alone.

The project owner agreed to the first two suggestions, and to skipping pushes that change only documents. The third was not taken: `cargo check` makes no machine code, so the optimization level hardly matters to it, and a profile for CI only would be one more setting in `Cargo.toml`.

### What was done

- `.github/workflows/build.yml`:
  - On push and pull requests, `cargo check --locked` instead of `cargo build --locked`. It finds what the build found except errors at the last stages, such as linking.
  - Run by hand (`workflow_dispatch`: the Actions page, or `gh workflow run build.yml`), the full `cargo build --locked`, for example after raising VectorCraft's rev. The Windows build stays as it was, run by hand.
  - `paths-ignore` (`docs/**`, `**.md`, `LICENSE`): a push or pull request that changes only those doesn't run it. No `.md` file is read by the build (no `include_str!` of one).
  - rust-cache keeps a cache for the check and one for the build (`key`), since they leave different results: with one key, a check restoring the build's cache would find nothing to reuse and, the key already saved, never save its own.
  - Concurrency is grouped by the event too, so that a push doesn't cancel a build run by hand.
- Design policy section 1.1 (Linux); `README.md` and `README.ja.md` (Requirements).

### Commands run and results

| Command | Result |
|---|---|
| `gh run list` / `gh run view --json jobs` / `gh run view --log` (run 39547554230) | 438 s in all, the build step 359 s; it compiled the four crates above |
| `git show --name-only` over the commits since 2026-10-18 | 42 commits, 20 of them only documents |
| Locally, after touching `vendor/vectorcraft-svg/src/lib.rs`: `cargo check --locked --offline`, then `cargo build --locked --offline` | The same four crates: check 5.6 s, build 61 s (8 cores; GitHub's machines have 2) |
| The workflow read with Ruby's YAML parser | The triggers, `paths-ignore`, the two steps' conditions and the concurrency group as written |

### Next steps

1. After the push, see how long the check takes on GitHub Actions. The first run has no check cache yet and checks every dependency; the runs after it reuse that cache
2. Check from Claude Code in a new conversation (`RUST_LOG=debug`), as in the entries before
3. Not decided: process isolation, after step 2
4. Not decided: a test of the 2026-07-28 version (`server/discover` and per-request metadata)

## 2026-10-21 Check from Claude Code with real files

### Policy

The check the entries before left as the next step: real files from other apps sent through uploads, with requests a person would make, to see what the AI does with ArtServer's tools. The requests were made by the project owner in a Claude Code started in a folder holding the test files, which knew nothing of ArtServer's documents, so that the AI found the tools and commands by itself. What the AI did was read afterwards from the server's log, and the files it wrote were compared with renderings by another PDF reader (poppler's `pdftoppm`).

### Setup

- The token file (`~/.config/artserver/token`) and Claude Code's registration of ArtServer, both made on 2026-10-18, were gone: `claude mcp list` didn't show it, and `~/.claude.json` had no MCP server in any folder. Why is not known. A new token was made, and ArtServer was registered again with `claude mcp add` (local scope) in the folder of the test files; `claude mcp list` there showed it connected.
- The release build of the entries before, started with `RUST_LOG=debug` and its log kept in a file. Default settings.
- The test files: `PDF互換.ai` (Illustrator 30.8, saved with PDF compatibility; 400 × 300 pt; a rectangle, an ellipse, a star, another rectangle, "ArtServer テスト" in Hiragino Sans W6 and "Hello, Illustrator" in Helvetica Neue), `nonPDF互換.ai` (the same art saved without PDF compatibility: its PDF part is Illustrator's placeholder page), `all_photos.pdf` (made with ReportLab; A4, one page, eight JPEG photos of 1280–1920 pixels, 3.4 MB) and the photos themselves as JPEG files.

### Results

| Request | What the AI did | Result |
|---|---|---|
| Open `PDF互換.ai` and show a preview | `session_create`, `upload_create`, the PUT, `open_upload` (149 ms), then `render_preview` and `doc_inspect` at once | ArtServer's preview matches poppler's rendering: the places, the colours, the ellipse's transparency over the rectangle, the star's stroke and the W6 text |
| Arrange the photos of `all_photos.pdf` in a new document | Its first call used the session of the first request, which the server had closed after 30 minutes unused; the answer "unknown or expired session; create one with session_create" was enough for it to make a new one. `open_upload` (305 ms), then nine `command_list` searches ("group", the Edit menu, "select", "document", `edit.paste`, `select.set`, Window › Transform, "bounds", `document.activate`). It copied the eight photos with `select.set` and `edit.copy`, made a landscape A4 document, pasted them with `edit.pasteInPlace`, and set each photo's place and size in one atomic `command_batch` of `select.set` and `object.setBounds`, keeping their proportions | Two rows of photos (five and three) |
| Open `nonPDF互換.ai` | `upload_create`, the PUT, `open_upload` (46 ms) | Opened whole, without a warning: the same art as `PDF互換.ai` (see below) |
| Place a photo into `PDF互換.ai`, add a title and export PDF | `open_upload`, `document.node`, `list_fonts`; one atomic `command_batch` widening the artboard to 600 × 360 pt and moving the art down; a JPEG uploaded and placed into a rectangle with `place_upload` (20 ms); `add_text` "PDF互換テスト" in Hiragino Sans; searches for "font" and "character", then `text.setStyle` to W6; `export_document` PDF (30 ms) | 1.1 MB. Hiragino Sans W6 and Helvetica Neue embedded, the photo kept as JPEG; it renders as the preview showed |
| Trace the photo | `command_list` "trace", `imageTrace.presets`, `imageTrace.make` with "Low Fidelity Photo" (953 ms), previews (one at 2,400 pixels), `export_document` `.ai` (1,229 ms) | 30 MB; the photo became paths (object ids reached about 27,700); it renders correctly |
| Open a file sent from the upload page | `upload_create` without a name; the project owner opened the URL in a browser, chose a JPEG and clicked Send; `open_upload` 72 s later (8 ms), a preview, `export_document` `.ai` | The photo opened as a document of 1280 × 1920 pt |

The check items of the entries before:

| Item | Result |
|---|---|
| Opening and placing real files through uploads | Done: both `.ai` files, a PDF and JPEG photos opened, and a photo was placed |
| Whether the AI finds and uses the opened commands | Yes: it searched with `command_list` and used `select.set`, `edit.copy`, `edit.pasteInPlace`, `object.setBounds`, `artboard.setProps`, `object.move`, `text.setStyle`, `document.node`, `imageTrace.presets` and `imageTrace.make`, through `command_run` and `command_batch` (atomic where it changed several objects). Text styles were not tried |
| Installed fonts rather than the `bundled` ones | Yes: it called `list_fonts` before adding text and took Hiragino Sans, the font of the file's own text |
| `session_close` | Never called, in any of the requests. The server closed the unused session after 30 minutes, as it should |
| The MCP protocol version | **2026-07-28.** Claude Code first sends `server/discover`, then makes every request in the 2026-07-28 version. No test covers that version (section 13.2 #1 of the design policy), but the real client works through it |
| A person clicking Send on the upload page | Works |
| Crashes, hangs, time and memory | None; the slowest call took 1.2 s (the 30 MB `.ai` export); the server's RSS was about 160 MiB after an hour and about 100 MiB after 75 minutes; the only error was the expired session |
| Opening an exported `.vectorcraft` in the VectorCraft desktop app | Not tried |

Findings:

- **An `.ai` saved without PDF compatibility opens too.** When a file's PDF part is only Illustrator's placeholder page, the engine reads Illustrator's own copy of the art kept in the file (`AIPrivateData`) instead (VectorCraft `crates/engine/src/cmd/fileio/load.rs:242-245`). Its error for such files, "save it again with PDF compatibility on", is for when that copy can't be read. The README, the formats upload_create lists (`uploads::ACCEPTED`) and the tools' descriptions say "saved with PDF compatibility", narrower than what works. `.ai` files in the old PostScript form (Illustrator 8 and earlier) are still not taken by uploads.
- **Previews have a transparent background.** Both previews were RGBA PNGs whose background was fully transparent (no white pixels); one was shown with white behind it and one with black. The document has no black, but the AI may take the background for black.
- `LocalSessionManager` (`src/lib.rs:91`) is not needed by Claude Code, which keeps no protocol session in the 2026-07-28 version. Nothing was decided about it.

### Commands run and results

| Command | Result |
|---|---|
| `claude mcp add --transport http artserver …` in the folder of the test files, then `claude mcp list` there with the server running | Connected |
| The server's log read for each tool call (name, arguments, time, errors) | The figures above |
| `pdfinfo`, `pdffonts`, `pdfimages -list` and `pdftoppm` on the test files and the files the AI exported | The fonts, images and renderings above |

### Next steps

1. Not tried yet: text styles (`charStyle.*`, `paraStyle.*`) from Claude Code, and opening an exported `.vectorcraft` in the VectorCraft desktop app
2. Not decided: whether to describe uploaded `.ai` files without "saved with PDF compatibility" (README, `uploads::ACCEPTED`, the tools' descriptions)
3. Not decided: whether to do anything about `session_close` never being called (the server closes unused sessions after 30 minutes), and about previews' transparent background
4. Not decided: process isolation. The measurement, the endurance test and this check are all in
5. Not decided: a test of the 2026-07-28 version (Claude Code uses it), and what to do with `LocalSessionManager`
6. After the next push that changes code, see how long the cached check takes on GitHub Actions, and that a push of documents alone doesn't run it

## 2026-10-21 A test of the 2026-07-28 version, and `NeverSessionManager`

### Policy

The check from Claude Code showed that it uses the 2026-07-28 version, which no test covered: the E2E tests used the versions before it, through rmcp's client (2025-11-25) and by hand (2025-06-18 and 2025-11-25). ArtServer leaves that version to rmcp, so a change in rmcp could break it while every test passed.

rmcp 3.5.1's code was read on what it asks of a 2026-07-28 request (`src/transport/streamable_http_server/tower.rs`, `src/transport/common/mcp_headers.rs`, `src/model/meta.rs`): the `MCP-Protocol-Version` header; `Mcp-Method`, and `Mcp-Name` for a tool call, matching the body; and in the params' `_meta`, `io.modelcontextprotocol/protocolVersion` and `io.modelcontextprotocol/clientCapabilities`, without which the request gets 400. The project owner agreed to two changes:

- A test that sends the exchange by hand, as the test of older versions does (2026-10-19), rather than switching rmcp's client to its discover mode (`ClientLifecycleMode::Discover`) for every E2E test: a client of another SDK, as Claude Code is, can catch what rmcp's own client and server would agree on wrongly, and the tools behave the same in every version, which the other E2E tests already cover. The server's log shows only what rmcp read, not Claude Code's raw requests, so the test follows the rules as rmcp enforces them.
- `NeverSessionManager` in place of `LocalSessionManager`. With `with_legacy_session_mode(false)`, rmcp serves every request without protocol sessions, and `LocalSessionManager` went unused (noted on 2026-10-19); rmcp documents `NeverSessionManager` as the manager that disables sessions. The behavior doesn't change.

### What was done

- `tests/e2e.rs`: `latest_clients_work_without_initialize`, with the helper `latest_rpc` (headers and `_meta` of a 2026-07-28 request) and the constant `LATEST`:
  - `server/discover`: 2026-07-28 among the supported versions, the server's name in `_meta`, the tools capability
  - `tools/list`: the 25 tools, in one page
  - Tool calls, each in a request of its own: `session_create`, `document_new`, `draw_shape`, `export_document` (the SVG has the rectangle's colour) and `session_close`. Every answer is plain JSON with no `Mcp-Session-Id` (checked by `rpc`)
  - A tool call without the `_meta` gets 400, its error naming `_meta`: the server holds the request to that version's rules and doesn't take it for an older version's
  - GET `/mcp` gets 405
- `src/lib.rs`: rmcp is given `NeverSessionManager`, with a comment on why no protocol sessions are kept.
- Design policy sections 4.4 and 13.2 (#1, #10).

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --offline --locked` | All 82 passed (55 unit, 25 E2E, 2 for the PDF backend) |
| The new test against a server whose `ServerHandler` advertises only 2025-11-25 and 2025-06-18 (`supported_protocol_versions`, added for the run, then removed; `git diff` showed `src/tools.rs` unchanged) | The new test failed at `server/discover` (400); the test of older versions passed |
| `cargo clippy --all-targets --offline --locked` / `cargo fmt --check` | No warnings / no changes, after `cargo fmt` reflowed the new test |

### Next steps

1. Push, and see how long the cached check takes on GitHub Actions (this push changes code)
2. Not tried yet: text styles (`charStyle.*`, `paraStyle.*`) from Claude Code, and opening an exported `.vectorcraft` in the VectorCraft desktop app
3. Not decided: whether to describe uploaded `.ai` files without "saved with PDF compatibility" (README, `uploads::ACCEPTED`, the tools' descriptions)
4. Not decided: whether to do anything about `session_close` never being called, and about previews' transparent background
5. Not decided: process isolation

## 2026-10-21 `.ai` files saved without PDF compatibility, `session_close`, and the cached CI check

### Policy

Two open points of the check from Claude Code, looked at before changing anything:

- **`.ai` saved without PDF compatibility.** The check found that one opens whole, and the entry said the wording "saved with PDF compatibility" was narrower than what works. Trying the same file in each way showed otherwise: only `open_upload` without `pages` reads the art, from Illustrator's own data in the file (VectorCraft `crates/engine/src/cmd/fileio/load.rs:186-195`, which skips that data when pages are picked, and `:236-245`). `open_upload` with `pages` and `place_upload` bring in the notice page Illustrator writes as the PDF part ("save it again with PDF compatibility…"), reported as a success with the warning "only the PDF-compatible part of this file was read: art outside its artboards…", which doesn't say what happened. "Saved with PDF compatibility" is the condition under which a file works every way, so the project owner chose to keep it in what the AI reads (`uploads::ACCEPTED`, the tools' descriptions) and to note the rest for people. Whether to report the success with the notice page to VectorCraft is not decided.
- **`session_close` never called.** The check's entry and the explanation before it relied on the 2026-10-19 note that the server's instructions don't mention `session_close`; that was fixed the same day (`e690bc2`): the instructions and `session_close`'s own description both say to close the session when the work is done. In the check, the AI did requests 2 to 6 in one session (06:43–07:06 UTC) while the project owner kept asking, so the work was never done; closing after each request would have discarded the documents. The server closes unused sessions after 30 minutes. The project owner chose to change nothing.

### What was done

- `README.md` and `README.ja.md` (Sending files to ArtServer): how an `.ai` saved without PDF compatibility opens and places, and the advice to save with PDF compatibility, Illustrator's default.
- Design policy section 4.6 (Formats).

### Commands run and results

| Command | Result |
|---|---|
| A script sending `nonPDF互換.ai` to the release build: `open_upload` named `.ai`, without a name, and with `pages` "1"; `place_upload` with and without `page` | Opened whole in the first two (the artboard's name from Illustrator, "アートボード 1"); the notice page in the other three, each a success with the warning above. Previews of the last two show the notice text |
| `gh run view` of run 39562121287 (commit `c1087d6`, the first check with its cache) | Succeeded in 51 s in all: 10 s restoring the cache, 28 s checking (`vectorcraft-svg`, the engine, `vectorcraft-mcp` and `artserver`, as before). The cached build took 438 s |

### Next steps

1. Not tried yet: text styles (`charStyle.*`, `paraStyle.*`) from Claude Code, and opening an exported `.vectorcraft` in the VectorCraft desktop app
2. Not decided: whether to report to VectorCraft that an `.ai` without PDF compatibility, placed or opened with pages, comes in as its notice page reported as a success
3. Not decided: whether to do anything about previews' transparent background
4. Not decided: process isolation

## 2026-10-22 The last two items of the check from Claude Code: text styles, and the desktop app

### Policy

The two items the entries before left untried, done on 2026-10-21 after them in the same way as the check from Claude Code: the project owner made the requests in a Claude Code started in the folder of the test files, with the same release build, and the server's log was read afterwards. The project owner opened the files the AI wrote in Illustrator and in the VectorCraft desktop app. Nothing in ArtServer was changed.

### Results

| Request | What the AI did | Result |
|---|---|---|
| Make character styles from the two texts of `PDF互換.ai`, apply them, and export `.ai` | Its first call used the session of the request before, closed by then for being unused; it made a new one and opened the file. `charStyle.list`, then one atomic `command_batch`: `charStyle.new` 見出し from "ArtServer テスト" and 本文 from "Hello, Illustrator", and `charStyle.apply` of each to its text. It looked at the text with `document.node`, put the tracking of "テ" back to −50 with `text.setRangeStyle` (`start` 10, `end` 13; see below) and exported `.ai`. It then sent that file back through an upload, opened it and listed the styles | In ArtServer the styles survive the export: 見出し Hiragino Sans W6 28 pt, 本文 Helvetica Neue 18 pt. In Illustrator "ArtServer テスト" is three text objects (see below) |
| Draw a picture and export `.vectorcraft` | `document_new` "秋の夜" 600 × 400 pt; one atomic `command_batch` of shapes (a sky in a gradient, 22 stars, a moon, hills and trees); `pathfinder` `minusFront` for the moon's shape; `add_text` "秋の夜" in Hiragino Mincho ProN 36 pt and a caption in Helvetica Neue 9 pt; tracking 200 on the caption with `text.setStyle`; `export_document` `.vectorcraft`; then the file sent back through an upload, opened and previewed | Opens in ArtServer as drawn. The VectorCraft desktop app (`/Applications/VectorCraft.app`, 0.13.1) opens it with the notice 「見つからないフォント: Hiragino Mincho ProN Regular — W3 で代用」 (see below) |

Findings:

- **In Illustrator, "ArtServer テスト" came in as three text objects, one for each run.** "ArtServer テスト" in `PDF互換.ai` is one text in Illustrator, with kerning before "ス". Opened in ArtServer without the AI touching it, it is one text of three runs, "ArtServer ", "テ" and "スト", "テ" with tracking −50: the engine reads the file's PDF part, where that kerning is a move between pieces of text. `charStyle.apply` to the whole text made it one run with tracking 0. The AI saw the change of look and put −50 back on "テ" (`start` and `end` are UTF-8 byte offsets, VectorCraft `crates/engine/src/cmd/typecmd.rs:444`), which made three runs again. VectorCraft writes each run as a text block of its own (`BT` … `ET`) in the PDF part: `PDF互換_文字スタイル.ai` has three blocks for that text and one for "Hello, Illustrator", and `PDF互換.pdf` of the check before, where the AI didn't touch that text, has the same three. The export holds none of Illustrator's own data (`AIPrivateData`), so the PDF part is what Illustrator reads. Runs, blocks and objects agree in this one file, but that Illustrator makes one object of each block is not established: Illustrator's own `PDF互換.ai` has both texts in a single block of its PDF part and still shows two texts, yet Illustrator opens that file from its own data, so it says nothing about how a PDF part is read. A text of one run was not tried in Illustrator: the title "PDF互換テスト" of `PDF互換.pdf`, styled only as a whole, is one block with its spacing inside it (`TJ`), but that file was not opened in Illustrator. What this check shows is that putting the look back made the text come apart in Illustrator; whether some way keeps both is not known. The AI knew how to style part of a text; what it can't see is how Illustrator shows the file.
- **The character styles are only in ArtServer's own data in the `.ai`.** Illustrator reads the PDF part, so they are not expected to show there; not looked at in Illustrator.
- **A font given without a style keeps the style "Regular".** `add_text` passes only the family (`font`) to `text.create` and has no style argument (VectorCraft `crates/mcp/src/tools.rs:710`). `text.create` and `text.setStyle` change the style only when one is given (`crates/engine/src/cmd/create.rs:583-588`, `typecmd.rs:574-579`), so the text keeps the default "Regular" (`crates/doc/src/text.rs:257`). `text.setRangeStyle`, by contrast, takes the family's closest style when the family has no face of the old one (`crates/engine/src/cmd/textedit.rs:459-470`). The same code is in v0.14.0. `秋の夜.vectorcraft` stores Hiragino Mincho ProN "Regular", but that family has only W3 and W6. ArtServer draws it with the nearest weight without a word (`crates/text/src/fontdb.rs:2250`), so its preview looked right; the desktop app reports the font as missing and draws W3, which looks the same. The caption's Helvetica Neue has a Regular face, so no notice came for it. Giving the style (`text.setStyle` with `style` "W3", or `text.create` with `style`) would avoid the notice.

### Commands run and results

| Command | Result |
|---|---|
| The server's log read for each tool call | The calls above |
| A script inflating the content streams of `PDF互換_文字スタイル.ai` and `PDF互換.pdf` and listing their text blocks | In both, three blocks for "ArtServer テスト" (10, 1 and 2 glyphs) and one for "Hello, Illustrator"; `PDF互換.pdf` also has one for its title "PDF互換テスト" |
| On 2026-10-24, the script written again and run on these two and on `PDF互換.ai`, and the log read for the title of `PDF互換.pdf` | The two exports as above, neither with `AIPrivateData`. The title's block has spacing inside it (`TJ`); the AI made the title with `add_text` and gave it W6 with `text.setStyle` without `start` or `end`. `PDF互換.ai`: "ArtServer テスト" and "Hello, Illustrator" in one block, and `AIPrivateData` |
| `gzip -dc` of `秋の夜.vectorcraft` | The title's style: `"font_family":"Hiragino Mincho ProN","font_style":"Regular"` |
| `fc-list` | Hiragino Mincho ProN has W3 and W6 |
| `gh api` for `crates/mcp/src/tools.rs` and `crates/engine/src/cmd/typecmd.rs` at v0.14.0 | `add_text` and `text.setStyle` as at v0.13.1 |

### Next steps

1. VectorCraft v0.14.0 was released on 2026-10-21 at 07:46 UTC, with the fix of the Japanese weights (PR #2896): raise the pin, remove `vendor/vectorcraft-svg` and its `[patch]`, classify the new commands, check the weight selection, and see whether the points below still happen with it
2. Not decided: what to do about Illustrator splitting a text (a README note, a line in the AI's instructions, a report to VectorCraft, or nothing). The project owner tests more cases in Illustrator first
3. Not decided: what to do about the "Regular" style (a report to VectorCraft, telling the AI to give a style, or nothing)
4. Not decided: whether to report to VectorCraft that an `.ai` without PDF compatibility, placed or opened with pages, comes in as its notice page reported as a success. It could go with 2 and 3
5. Not decided: whether to do anything about previews' transparent background
6. Not decided: process isolation
7. Not checked yet: whether `artserver-check.vectorcraft` (2026-10-19) opens in the desktop app without a notice
8. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 Updated VectorCraft to v0.14.0, and removed the `vectorcraft-svg` replacement

### Policy

The project owner's local VectorCraft clone was pulled to `8bf090b` (main, 492 commits after v0.16.0); the latest release is v0.16.0 (`1019075`, 2026-10-22). Reading v0.13.1 against v0.16.0 showed two changes that need ArtServer's code changed, both first released in v0.15.0: `AutomationRoots::new` takes lists of folders instead of one, and `draw_shape` and `draw_path` run the creation and styling as one `command.batch` (upstream #3545), a command ArtServer's allowlist refuses, so both tools would fail. The project owner wants upstream's fix of the Japanese font weights to replace ArtServer's patch, so the update is split in two: first v0.14.0 (`ad0566943ab9741e6356bbc9b53c3cc09895068d`, 2026-10-19, 460 commits after v0.13.1), the first release with the fix (PR #2896, `eec304d`) and without those two changes, with the patch removed; then v0.16.0. This way the first step changes only who fixes the weights.

Before the change, the code was searched for other fixes of VectorCraft bugs made in ArtServer: there are none. What ArtServer adds is not a bug fix and is still missing upstream in v0.16.0, so it stays: `list_fonts` (VectorCraft's tools still have no font list) and the check of unknown arguments (`src/engine_host.rs:316`; the engine still checks them only in its own tests). `[patch.crates-io]` (the PDF backend) is VectorCraft's own setting copied over, the same craft-libs `ca50d63` in v0.14.0 and v0.16.0.

Upstream's fix compared with the patch, by reading the code of v0.14.0 and v0.16.0: the SVG export writes a text's weight through `font_props` → `font_descriptor` (`crates/svg/src/css.rs`) → `style_weight` (`crates/text/src/fontdb.rs`), and `style_weight` now reads "W" and one digit as the digit × 100, at least 100, as the patch did in `font_descriptor`. The weights are the same for W0–W9. Upstream splits the style name at any character that is not an ASCII letter or digit (the patch: spaces, `-` and `_`), and its fix also reaches font selection (the nearest weight, and `is_bold` of craft-fonts counts W6 and above as bold). Upstream's test `crates/svg/tests/font_weights.rs` exports SVG and checks W0 100, W3 300, W4 none, W6 600 and W9 900.

### What changed and how it was handled

| Item | Details |
|---|---|
| commit | Raised the 5 VectorCraft entries in `Cargo.toml` to `ad05669` (v0.14.0) |
| `vendor/vectorcraft-svg` | Removed, with `vendor/patches/vectorcraft-svg.diff` and `[patch."https://github.com/storytold/vectorcraft"]` in `Cargo.toml`. `vendor/README.md` and `vendor/README.ja.md` now say that no crate is patched, list the removed patch, and keep how to make a copy and the steps for updating |
| `Cargo.lock` | Only the 22 VectorCraft crates changed (0.13.1 → 0.14.0, and the rev); `vectorcraft-svg` now comes from GitHub. No other crate moved |
| PDF patches and build settings | Same in VectorCraft v0.14.0 (craft-libs `ca50d63`; the workspace adds only the `tga` feature of `image`). Unchanged |
| ArtServer's code | No changes needed. The comment of the weight test (`src/engine_host.rs:664`) now points to upstream's fix |
| New commands in v0.14.0 | 7: `edit.clearHistory`, `library.moveGroup`, `object.objectsOnPath.attach`, `object.objectsOnPath.expand`, `object.objectsOnPath.options`, `path.moveAnchor`, `select.color`. Not on the allowlist, so closed; classified with v0.16.0's |
| License notices | `about.toml`: `vectorcraft-svg` reads its license from GitHub like the other VectorCraft crates. `about.hbs`: the VectorCraft entry. Regenerated |
| Documents | Design policy chapter 8 (no replacement at present; the referenced commit) and its revisions; `docs/architecture.md` (the referenced commit) |

### Commands run and results

| Command | Result |
|---|---|
| `git diff v0.13.1 v0.16.0` and others in the local VectorCraft clone (no fetch) | As in the policy above. No allowlisted command was removed or renamed up to v0.16.0 |
| `cargo build` (online, updating `Cargo.lock`) | Succeeded in 1m 11s, no warnings |
| `git diff Cargo.lock` | As in the table above |
| `cargo test --locked` | All 82 passed (55 unit, 25 E2E, 2 for the PDF backend). `japanese_weight_names_reach_the_svg` passed without the patch: Hiragino Sans W6 `font-weight="600"`, Hiragino Mincho ProN W3 `300`, Inter Regular none, Source Sans 3 Bold `bold` |
| `cargo clippy --all-targets --locked` / `cargo fmt --check` | No warnings / no changes |
| `cargo deny check` | bans, licenses and sources ok; **advisories failed**: RUSTSEC-2026-0386 (tokio, `AsyncFd::new` and related constructors violate I/O safety; fixed in 1.51.6 and 1.53.3). `Cargo.lock` has tokio 1.53.1, unchanged by this update; the advisory is new since the last check. ArtServer doesn't use `AsyncFd` itself |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded. Only the VectorCraft entry and the crate versions changed |

### Checking the weights with the new build

The project owner restarted ArtServer with the new build (`target/debug/artserver`, built 08:17, started 08:26), and the tools were used from Claude Code. One document of 600 × 460 pt, made with one atomic `command_batch` of `text.create` with a `style`: Hiragino Sans W1, W3, W6 and W9, Hiragino Mincho ProN W3 and W6, and two Hiragino Mincho ProN texts in styles the family lacks, "Regular" and "Bold". It was exported as SVG, PDF, PNG and `.ai` to `~/Desktop/artserver-output/v0140-weight-check.*`; the project owner opened the SVG and the `.ai` in Illustrator.

| Check | Result |
|---|---|
| `render_preview` | Each text in its weight. "Regular" drawn in W3 and "Bold" in W6 (the nearest weights) |
| `font-weight` in the SVG | Hiragino Sans W1 `100`, W3 `300`, W6 `600`, W9 `900`; Hiragino Mincho ProN W3 `300`, W6 `600`; "Regular" none, "Bold" `bold` |
| Fonts in the PDF and the `.ai` | HiraginoSans-W1, W3, W6, W9 and HiraMinProN-W3, W6, and no others: "Regular" was set in W3 and "Bold" in W6 |
| SVG in Illustrator | The weights look right. **Illustrator warns on opening**: 「ドキュメントで使用されているフォントは、システムにないか、形式が異なります。」 listing 「serif:」, with 「一部の字体切り換え文字は、このバージョンの Illustrator では使用できません。」 |
| `.ai` in Illustrator | No warning |

The warning comes from a change in v0.14.0 that is not about the weights: the SVG export adds a generic family to `font-family` (upstream #3135, `0f855be7`), so `'Hiragino Mincho ProN'` of v0.13.1 (`sample.svg` of 2026-10-18) is now `'Hiragino Mincho ProN', serif`, and Hiragino Sans gets `, sans-serif`. Upstream added it so that viewers without the font draw the right kind of face. Illustrator seems to look for `serif` as a font; why `sans-serif` isn't listed is not known. Only the SVG and CSS export write it (`crates/svg/src/css.rs:117`); `.ai` and PDF are written by the PDF backend, which names the fonts themselves, and the `.ai` has no `serif` anywhere. Upstream `main` (`8bf090b`) still writes it.

The project owner decided to note in the README that a file to edit in Illustrator should be exported as `.ai`, and SVG is for browsers and other viewers, without reporting to VectorCraft or patching ArtServer. The note is in "Known limitations" of `README.md` and `README.ja.md`.

### Next steps

1. Not decided: the tokio advisory (RUSTSEC-2026-0386): raise tokio to 1.53.3 or later
2. The second step, v0.16.0: `AutomationRoots::new`, how GuardedBackend treats the `command.batch` that `draw_shape` and `draw_path` now run, and classifying the new commands (17 since v0.13.1)
3. Not decided: what to do about Illustrator splitting a text, and about the "Regular" style (`add_text` still has no style argument in v0.16.0); whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
4. Not checked yet: whether `artserver-check.vectorcraft` (2026-10-19) opens in the desktop app without a notice
5. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 tokio 1.54.1 for RUSTSEC-2026-0386

### Policy

`cargo deny check` of the entry before failed on RUSTSEC-2026-0386 (tokio 1.53.1: `AsyncFd::new` and related constructors violate I/O safety; fixed in 1.51.6, and in 1.53.3 and later). ArtServer doesn't call `AsyncFd` itself. The VectorCraft crates ArtServer uses don't depend on tokio (in ArtServer's `Cargo.lock` it comes through ArtServer, axum, hyper, rmcp and their helpers); VectorCraft's own `Cargo.lock` has tokio 1.53.1 at v0.13.1 and v0.14.0, and 1.54.0 at v0.16.0 and `main` (bumped along with craft-window in `cb0a7d9`, not for the advisory; 1.54.0 is yanked). The project owner chose to follow VectorCraft's 1.54 line: 1.54.1 (2026-10-21, the latest; not 1.53.3, the smallest change). `Cargo.toml` keeps `tokio = "1"`.

### What changed and how it was handled

| Item | Details |
|---|---|
| `Cargo.lock` | Only tokio's entry: 1.53.1 → 1.54.1, and its checksum (`b52fd32…`, the same as crates.io's). `cargo update -p tokio --precise 1.54.1` also moved six unrelated crates (errno, quinn-udp, rustix, rustls-platform-verifier, tempfile and winapi-util) from windows-sys 0.61.2 to 0.52.0, both already in the lock, which only matters on Windows. So `Cargo.lock` was restored and only tokio's entry was changed; tokio's dependency list is the same in 1.53.1 and 1.54.1, and the builds with `--locked` below accept the file |
| License notices | Regenerated: only the tokio line changed |

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --locked` | Succeeded in 15 s (tokio, tokio-util, tokio-stream and artserver rebuilt), no warnings |
| `cargo test --locked` | All 82 passed |
| `cargo clippy --all-targets --locked` / `cargo fmt --check` | No warnings / no changes |
| `cargo deny check` | advisories, bans, licenses and sources ok, no warnings |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Next steps

1. The second step, v0.16.0: `AutomationRoots::new`, how GuardedBackend treats the `command.batch` that `draw_shape` and `draw_path` now run, and classifying the new commands (17 since v0.13.1)
2. Not decided: what to do about Illustrator splitting a text, and about the "Regular" style (`add_text` still has no style argument in v0.16.0); whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
3. Not checked yet: whether `artserver-check.vectorcraft` (2026-10-19) opens in the desktop app without a notice
4. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 One author for every commit, before going public

### Policy

Before making the repository public, the project owner had every commit's author and committer set to `roundshape <99551120+roundshape@users.noreply.github.com>`, GitHub's private address of the repository's owner. Before this, 38 commits (2026-10-19 to 2026-10-21) were by `kasuya` with no address, and 25 by `roundshape <roundshape2000@gmail.com>`, an address tied to another GitHub account.

### What changed and how it was handled

| Item | Details |
|---|---|
| History | `git filter-branch --env-filter` over `main`: all 63 commits. Their files, messages and dates are unchanged; only the IDs changed |
| Commit IDs in this file | The 8 IDs of ArtServer's own commits in the entries before were replaced with the new ones. The GitHub Actions run numbers in those entries are unchanged, and the runs show the old IDs |
| Git setting | `user.email` of this repository (`.git/config`) is the address above, so new commits use it |

### Commands run and results

| Check | Result |
|---|---|
| Commits before and after | 63 and 63; every commit's tree, author date and committer date the same; messages identical; the last tree identical |
| Authors and committers after | All `roundshape <99551120+roundshape@users.noreply.github.com>` |
| Own commit IDs in commit messages | None, so no message needed changing |

## 2026-10-25 A security policy, before going public

### Policy

Before making the repository public, the project owner decided to publish `docs/ARTSERVER_PROCESS_ISOLATION_REVIEW.md` and `docs/DEVELOPMENT_PLAN.md` as they are, and asked for a security policy. Reports go through GitHub's private vulnerability reporting, so no address is published. VectorCraft has no security policy of its own (none in `8bf090b`), so problems in its engine that affect ArtServer are taken here and passed on as needed.

### What was done

- `SECURITY.md` and `SECURITY.ja.md`: the supported version (the latest commit of `main`; no releases yet), how to report (the repository's Security tab › Report a vulnerability) and what to include, best-effort handling without a promised response time, published advisories of dependencies as ordinary issues, and the scope: the intended usage (design policy section 1.1), the kinds of report especially welcome, the known limitations of the README, and VectorCraft's engine.
- `README.md` and `README.ja.md` (Security): a line pointing to the policy.

### Next steps

1. Not done yet: turning on private vulnerability reporting in the repository's settings; until then the link the policy names doesn't appear
2. Not done yet: the Windows build of the current `main`, the repository's description, and whether to turn off its unused wiki
3. Then making the repository public

## 2026-10-25 The repository is public

### What was done

At the project owner's instruction, the repository was made public with `gh repo edit roundshape/ArtServer --visibility public --accept-visibility-change-consequences`, and private vulnerability reporting was turned on right after with `gh api -X PUT repos/roundshape/ArtServer/private-vulnerability-reporting`. GitHub offers private vulnerability reporting only for public repositories: tried while the repository was private, the same request returned 404, so the two steps were run one after the other.

### Commands run and results

| Check | Result |
|---|---|
| `gh api repos/roundshape/ArtServer` | `visibility` is `public` |
| `gh api repos/roundshape/ArtServer/private-vulnerability-reporting` | `enabled` is `true` |
| The repository page and `SECURITY.md` without logging in | Both 200 |
| GraphQL `isSecurityPolicyEnabled` / `securityPolicyUrl` | `true` / `https://github.com/roundshape/ArtServer/security/policy`: GitHub shows `SECURITY.md` as the policy |

### The repository's description and wiki

At the project owner's instruction, with `gh repo edit roundshape/ArtServer --description … --enable-wiki=false`:

- Description (the About box, search results and link previews): "Headless vector graphics server driven over MCP (Streamable HTTP), built on the VectorCraft engine", the same as `description` in `Cargo.toml`. No topics
- Wiki: turned off. The documents are the README and `docs/`, and the wiki was never used
- Issues stay on: `SECURITY.md` sends published advisories of dependencies to ordinary issues

Read back with `gh api repos/roundshape/ArtServer`: the description as above, `has_wiki` false, `has_issues` true, `visibility` public.

### Next steps

1. Running: the Windows build of the current `main` (run 40146146077, started 2026-10-25 00:17 UTC on `0400bff`; no cache in the new repository, so all VectorCraft crates are built)
2. Not decided: GitHub's secret scanning and Dependabot alerts, free for public repositories and off now (`cargo deny` checks published advisories locally)
3. The second step, v0.16.0: `AutomationRoots::new`, how GuardedBackend treats the `command.batch` that `draw_shape` and `draw_path` now run, and classifying the new commands (17 since v0.13.1)
4. Not decided: what to do about Illustrator splitting a text, and about the "Regular" style; whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation

## 2026-10-25 Updated VectorCraft to v0.16.0, with `command.batch` checked step by step

### Policy

The second step of the update (the entry on v0.14.0 above): the latest release, v0.16.0 (`10190753ef356ce8de7592626bcb99fd69db467c`, published 2026-10-23). Since v0.15.0, VectorCraft's `draw_shape` and `draw_path` make the object and style it with one `command.batch`, so that a step the engine refuses leaves nothing behind (upstream #3545), and ArtServer's allowlist refused `command.batch`. The project owner chose option A of the four considered: VectorCraft's tools may run `command.batch` when every step passes the checks a command of its own would (design policy section 4.7, with the options not taken). The project owner also agreed to open 16 of the 17 commands new since v0.13.1 and keep `library.moveGroup` closed.

Read in the engine before the change: its `command.batch` (`crates/engine/src/cmd/fileio/batch.rs`) runs each step with `execute_step`, refuses a batch inside a batch, resolves no references between steps, and on an error brings back the documents and the session's paint defaults, drawing mode, clipboard and Untitled count. Its `check_params` looks into a batch's steps (`crates/engine/src/cmd/params.rs`), but as the free function, without the check of `effect.setParams` that `Session::check_params` adds. `AutomationRoots::new` takes lists of folders since v0.15.0; an empty list of write roots refuses every write as `None` did (`crates/engine/src/file_access.rs`).

### What changed and how it was handled

| Item | Details |
|---|---|
| commit | Raised the 5 VectorCraft entries in `Cargo.toml` to `1019075` (v0.16.0) |
| `Cargo.lock` | Only the 22 VectorCraft crates changed (0.14.0 → 0.16.0, and the rev), and their dependency lists gained `chrono` (two crates) and `vello_cpu` (`vectorcraft-text`), both already in the lock. No other crate moved |
| PDF patches and build settings | Same in v0.16.0 (craft-libs `ca50d63`). Unchanged |
| `AutomationRoots::new` | `(Some(dir), None)` became `(&[dir], &[])` in `src/lib.rs` and two tests |
| `command.batch` (`src/policy.rs`) | `policy::check` lets `Caller::VectorCraftTool` run it when every step passes `check` as a command of its own; `batch_steps` refuses more than 256 steps, a step that isn't an object of `command` and `params`, and a batch inside a batch. A refusal reads as the engine's failed step (`batch step N (`id`) failed: …`), which `draw_shape` and `draw_path` read back to the step's own error. `Caller::ArtServer` still may not run it, and it isn't on the list, so `command_list` doesn't show it |
| Unknown arguments (`src/engine_host.rs`) | `execute_checked` runs `Session::check_params` on each step of a batch, in the same form, before the engine's check of the batch as a whole |
| Allowlist | The 16 commands, grouped with a comment. 626 commands in all. `library.moveGroup` is in the test of refused commands; `command.batch` left that list for a test of its own |
| Tests | `batches_are_open_to_vectorcraft_tools_with_every_step_checked` (policy) and `the_drawing_tools_style_their_objects_in_one_checked_batch` (engine host: `draw_shape` with a fill, opacity and name and `draw_path` work; a step with an unknown argument refuses the batch before it runs; a colour the engine refuses rolls `draw_shape` back, and the reply is the step's own error). `command_run` of `command.batch` with `prefs.set` joined the test of refusals |
| License notices | The VectorCraft entry in `about.hbs`, regenerated |
| Documents | Design policy sections 4.7 (`command.batch`, the new commands) and 6.1, chapter 8 and its revisions; `docs/architecture.md` (the referenced commit) |

### Commands run and results

| Command | Result |
|---|---|
| `cargo build` (online, updating `Cargo.lock`) | Succeeded in 1m 14s, no warnings |
| `cargo test --locked` | The first run: 1 failed. The engine's check of the batch as a whole looked into the steps first and gave the step's error without `batch step 0`, so the per-step check moved before it. Then all 84 passed (57 unit, 25 E2E, 2 for the PDF backend) |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | Lines added in this change were not formatted; `cargo fmt` changed only those, and the check then passed |
| `cargo deny check` | advisories, bans, licenses and sources ok |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded. Only the VectorCraft entry and the crate versions changed |

The Windows build of `0400bff` (before this change; run 40146146077, by hand) succeeded in 27 minutes, 25m 56s of it the build, with no cache in the new repository.

### Checking from Claude Code

The project owner restarted ArtServer with the new build (`target/debug/artserver`, built 09:49, started 10:25), and the tools were used from Claude Code in a document of 400 × 300 pt.

| Call | Result |
|---|---|
| `draw_shape` rounded rectangle: fill, `stroke` "none", `name`, `opacity` 80, `effects` `stylize.dropShadow` | Succeeded; the reply lists the name, opacity, paint and effect, and `doc_inspect` shows them on the object |
| `draw_shape` star: fill, stroke 3 pt, `dash` [6, 3], `join` round | Succeeded |
| `draw_path` from SVG path data: `fill` "none", stroke 6 pt, `cap` round | Succeeded |
| `draw_shape` with `fill` "not a colour" | Error "invalid parameters for `paint`: bad color "not a colour""; no ellipse left |
| `command_batch`, `atomic`, label 点を3つ: three `draw_shape` steps | Succeeded (`created` 5, 6, 7); one `undo` removed all three (`undone` 点を3つ) and `redo` brought them back |
| `command_run` of `command.batch`: `shape.rectangle`, then `prefs.set` | Refused before it ran: "batch step 1 (`prefs.set`) failed: command `prefs.set` is not allowed"; no rectangle made |
| `doc_inspect` | Six objects. The history has one step for each call: Rounded Rectangle, Star, Pen, 点を3つ (with v0.13.1 the styling took steps of its own) |
| `render_preview` | As drawn, the drop shadow included |

### Next steps

1. Not checked yet: the Linux CI and the Windows build of this change
2. Not decided: GitHub's secret scanning and Dependabot alerts
3. Not decided: what to do about Illustrator splitting a text, and about the "Regular" style (`add_text` still has no style argument in v0.16.0); whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
4. Not checked yet: whether `artserver-check.vectorcraft` (2026-10-19) opens in the desktop app without a notice
5. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 A font style the family doesn't have: reported upstream as #4128

### What was found

Text made with `add_text` in Hiragino Mincho ProN or Hiragino Sans, with no font style named, opened in the desktop app (0.16.0) with Missing Fonts: "Hiragino Mincho ProN Regular — W3 で代用", "Hiragino Sans Regular — W4 で代用". Drawing, PNG and PDF were right (W3 and W4), but the `.vectorcraft` kept the font style "Regular", which neither family has. "Font style" here is the face that the Character panel's font style menu shows (W3, W6, Regular, Bold…; `CharStyle::font_style`), not a character style of the Character Styles panel (`charStyle.*`).

Read in the engine (v0.16.0): `text.create` and `text.createInPath` start from the default "Regular" and keep it when only `font` is given (`new_type_style`, `crates/engine/src/cmd/create.rs`); `text.setStyle` keeps the text's previous font style (`set_style`, `crates/engine/src/cmd/typecmd.rs`). Only `text.setRangeStyle` takes the family's closest font style when the family lacks the one kept (`CharChange::apply`, `crates/engine/src/cmd/textedit.rs:499-511`). `add_text` has no `style` argument, so text in any family without "Regular" (Hiragino W0–W9, Morisawa and the like) gets this when no font style is named.

The project owner's view: when a request doesn't name a full face, text in an equivalent face is fine, even if the AI's choice varies a little; a font style that isn't installed is not.

### Checked in a scratch copy

In a document of 500 × 320 pt: two texts with `add_text` (Hiragino Mincho ProN, Hiragino Sans), a text made in Helvetica Neue Medium and moved to Hiragino Mincho ProN with `text.setStyle`, and the same with `text.setRangeStyle`.

| | Stored font styles | PDF export | Live-text SVG | Desktop app |
|---|---|---|---|---|
| v0.16.0 | Regular, Regular, Medium, W6 | Warned that three font styles were drawn in the closest one (W3, W4, W6) | `font-weight` 500 for Medium, drawn in W6 | Missing Fonts (the project owner, for a file of the two `add_text` texts) |
| Patched | W3, W3, W6, W6 | No warning | Weights match the PDF (300, 300, 600, 600) | Opened without a notice (the project owner) |

The patch applies `CharChange::apply`'s rule in `new_type_style` and `set_style` when `font` is given without `style`. It was made in a copy of VectorCraft v0.16.0, with a copy of ArtServer `46b7fe7` pointing its 22 VectorCraft crates at it through `[patch]`, both outside the repository; `cargo build` there succeeded in 1m 44s, and the project owner ran ArtServer from that build. A text in Helvetica Neue (which has Regular) kept Regular, and a text made with W6 named kept W6. The project owner's own request from another Claude Code (ヒラギノ明朝で「秋の夜長」、ヒラギノ角ゴで「読書の秋」) gave W3 and W3, and the file opened without a notice.

Seen but not verified: Hiragino Sans was drawn in W4 before the patch and stored as W3 after it. VectorCraft's `FontDb` picks the closest face among the faces it has already loaded (`face` and `find`), and another Claude Code had used Hiragino Kaku Gothic ProN W3 (in the same file as Hiragino Sans W3) in between, so the choice may depend on what the server used before. The project owner accepts this variation, and it was left out of the report.

### Reported upstream

storytold/vectorcraft#4128, posted by the project owner (2026-10-25 20:29), with the steps, the results, the Missing Fonts dialog and the diff. Related: #3229 (a font style the caller names that the family doesn't have). ArtServer changes nothing: the fix belongs in the engine, and ArtServer follows upstream.

The Linux CI (run 40150759011) and the Windows build (run 40151171676, by hand; 15m 33s, 14m 19s of it the build) of `46b7fe7` succeeded.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. The project owner restarts ArtServer from the repository's build; the scratch copy (about 7.3 GB) is deleted on the project owner's word
3. Not decided: GitHub's secret scanning and Dependabot alerts
4. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
5. Not checked yet: whether `artserver-check.vectorcraft` (2026-10-19) opens in the desktop app without a notice
6. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 `artserver-check.vectorcraft` in the desktop app 0.16.0, and the cleanup

### What was done

- The project owner opened `~/Desktop/artserver-output/artserver-check.vectorcraft` (2026-10-19, written by ArtServer with the engine of VectorCraft 0.13.1, format version 4) in the VectorCraft desktop app 0.16.0. It opened without any notice. Its texts are in Helvetica Neue Regular and Hiragino Sans W6, both font styles the families have, so the case of #4128 doesn't arise in it. Whether the look matches `artserver-check-reference.png` was not reported.
- The project owner restarted ArtServer from the repository's build (`./target/debug/artserver`, 20:35). The scratch copy of the font style patch (`style-patch`, 7.4 GB) was deleted on the project owner's word; no process used it.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. Not decided: GitHub's secret scanning and Dependabot alerts
3. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
4. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 Secret scanning, push protection and Dependabot alerts

### Policy

The project owner turned on three of GitHub's free features for public repositories. Dependabot security updates (pull requests made by GitHub) stay off: such a pull request rewrites `Cargo.lock`, which can move unrelated crates as `cargo update` did with tokio (windows-sys 0.61 → 0.52, the entry on tokio 1.54.1 above), and every change to `Cargo.lock` here is read before it goes in. An alert is fixed by hand instead. The CI doesn't run `cargo deny`, so until now a new advisory showed only when it was run by hand, as RUSTSEC-2026-0386 did.

### What was done

| Setting | How | State |
|---|---|---|
| Secret scanning | `gh api -X PATCH repos/roundshape/ArtServer` (`security_and_analysis`) | Enabled |
| Push protection | The same call | Enabled; a push with a secret is refused |
| Dependabot alerts | `gh api -X PUT repos/roundshape/ArtServer/vulnerability-alerts` (204) | Enabled |
| Dependabot security updates | Unchanged | Disabled |

Read back afterwards: the settings as above, 0 secret scanning alerts and 0 Dependabot alerts (the scans may still have been running), and 407 packages in the dependency graph, read from `Cargo.lock`. Dependabot matches crates from crates.io; the git dependencies (VectorCraft, craft-libs) aren't covered, so their advisories still come from following upstream.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation
4. Design policy 13.2 #12 still says that whether Claude Code's AI uses the tools correctly is not verified

## 2026-10-25 Design policy 13.2 #12: Claude Code's AI and the tools

### What was done

Design policy section 13.2 #12 still said that whether Claude Code's AI uses VectorCraft's tools and the generic tools correctly was not verified, though the checks from Claude Code of 2026-10-21 and 2026-10-22 did that, and the check of 2026-10-25 covered the tools changed in v0.16.0. The item now says verified, with what the AI did (commands found with `command_list` and run through `command_run` and atomic `command_batch`, installed fonts after `list_fonts`, uploads opened and placed, character styles made and applied, a new session after an expired one; with v0.16.0, `draw_shape` and `draw_path` in one checked batch, one `undo` for an atomic batch, a batch with a closed step refused before it ran) and what it can't see from the tools (a text styled in part coming apart in Illustrator, the "Regular" of #4128, and `session_close` never called). A line was added to the revisions.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; previews' transparent background; process isolation

## 2026-10-25 Previews on a white background

### Policy

The check from Claude Code of 2026-10-21 found that `render_preview` returned PNGs with a fully transparent background, shown once over white and once over black, so the AI may take the page for black. The project owner chose a white background, as an artboard looks, over letting the AI choose or leaving it. Only the preview changes: PNGs written by `export_document` still follow the document.

Read in the code before the change: VectorCraft's `render_preview` asks the backend for `ui.render`, and ArtServer's `GuardedBackend::render` (`src/backend.rs`) runs the engine's `document.export` as PNG with only `scale` and `artboard`. The engine's raster export takes `background` (`transparent`, `white`, `black` or a colour); without it, it follows the document's Background Contents, which is transparent by default (VectorCraft v0.16.0 `crates/engine/src/cmd/fileio/encode.rs:507-512`, `crates/doc/src/setup.rs:174-179`). So the transparency came from how ArtServer called the export, not from the engine.

### What changed

| Item | Details |
|---|---|
| `src/backend.rs` | `render` passes `"background": "white"` to `document.export`, with the reason in its comment |
| Test (`src/engine_host.rs`) | `previews_have_a_white_background`: a blue rectangle in a document of 300 × 200 pt, `render_preview` at 200 pixels, and its pixels read: two empty places opaque white, the rectangle opaque blue |
| `Cargo.toml`, `Cargo.lock` | `png` 0.18 as a dev-dependency, to read the pixels. It was already in the lock (through `image` and others), so `Cargo.lock` gained only `"png"` in ArtServer's own list, written by hand; no crate moved. `cargo deny` and `cargo about` leave dev-dependencies out |

### Commands run and results

| Command | Result |
|---|---|
| `cargo test --locked --offline` | All 85 passed (58 unit, 25 E2E, 2 for the PDF backend). The test was not run against the code before the change |
| `cargo clippy --all-targets --locked --offline` | No warnings |
| `cargo fmt --check` | The two places added were not formatted; `cargo fmt` changed only those, and the check then passed |
| `cargo deny --offline check` | advisories, bans, licenses and sources ok |

### Checking from Claude Code

The project owner restarted ArtServer with the new build (`target/debug/artserver`, built 20:58 by the tests). A document of 400 × 300 pt with a green star (`#22aa44`, black stroke 3 pt) and 「背景は白」 in Hiragino Sans, then `render_preview` at 400 pixels: shown on a white background. The PNG itself is RGB with no alpha channel (it was RGBA); its corners are (255, 255, 255) and the star's centre (34, 170, 68). The session was closed.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; process isolation

## 2026-10-25 Design policy 4.7: the white background of previews

### What was done

The row of `ui.render` in design policy section 4.7 now says that previews are rendered on a white background, as an artboard looks, why (the engine's default follows the document and is usually transparent, which a client may show over black), and that `export_document` still follows the document. A line was added to the revisions.

The Linux CI of `9555101` (the entry before; run 40191330958) succeeded.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: what to do about Illustrator splitting a text; whether to report the `.ai` without PDF compatibility; process isolation

## 2026-10-25 An `.ai` without PDF compatibility, placed in Illustrator: not reported

### What was found

The question left open since the entries of 2026-10-21: whether to report to VectorCraft that an `.ai` saved without PDF compatibility, placed (`place_upload`) or opened with `pages`, comes in as Illustrator's notice page and is reported as a success. The project owner placed `~/Desktop/artserver-output/nonPDF互換.ai` (the test file of 2026-10-21) in Illustrator: it came in as a linked file showing the same notice page (「これは PDF の内容を含めずに保存された Adobe® Illustrator® ファイルです。このファイルを他のアプリケーションに配置または開くには…」), not the art. The notice page is all such a file offers outside Illustrator's own data, and Illustrator places it too, so VectorCraft does what Illustrator does. Opening the file whole, both read Illustrator's own data.

### Decision

The project owner decided not to report it. ArtServer's advice stays as it is: `.ai` files saved with PDF compatibility (`uploads::ACCEPTED`, which `upload_create` returns to the AI and the upload page shows; design policy section 4.6).

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: what to do about Illustrator splitting a text; process isolation

## 2026-10-25 Illustrator splitting texts: a limit of the PDF-compatible `.ai`, noted in the README

### What was checked

The question left open since the entry of 2026-10-22: "ArtServer テスト" came in as three text objects in Illustrator. The project owner asked whether the AI had simply made several texts. `PDF互換_文字スタイル.ai` (the AI's export of 2026-10-21) sent back through an upload and opened (`restored: true`, from its editing data): "ArtServer テスト" is one text (`doc_inspect` with `kind` Type: two texts, the other "Hello, Illustrator"), whose `document.node` shows three runs, "ArtServer ", "テ" (tracking −50) and "スト". The AI had styled part of one text, not made several.

Two test files were made with ArtServer (Hiragino Sans W6 28 pt, `text.create` with `style`, `text.setRangeStyle` on bytes 10 to 13), exported as `.ai`, and their PDF parts read with a script that inflates the content streams and lists the text blocks (`BT` … `ET`). The project owner opened them in Illustrator.

| File (`~/Desktop/artserver-output/`) | Texts | Blocks in the PDF part | Texts in Illustrator |
|---|---|---|---|
| `文字の区切りテスト.ai` (400 × 300 pt) | 1. all one style; 2. "テ" with tracking −50; 3. "テ" in red | 1 + 3 + 3 = 7 | 7 |
| `文字の区切りテスト2.ai` and `.vectorcraft` (400 × 400 pt) | The same three, and 4. "ArtServer テスト", a line break and "改行した二行目", all one style | 1 + 3 + 3 + 2 = 9: text 4 has one block per line | 9 |

So Illustrator makes one text of each block, and VectorCraft writes one block for each stretch of one style on each line. The font's own kerning inside text 1 stays in its one block (`TJ`) and doesn't split it. The `.vectorcraft` keeps four texts.

Why: ArtServer's `.ai` is a PDF with VectorCraft's editing data and none of Illustrator's own data (`AIPrivateData`, which is undocumented), so Illustrator reads the PDF part, as it would any PDF. PDF has no text objects or paragraphs, only text drawn at places. The `.ai` and the PDF export share VectorCraft's PDF writer (`encode_ai` calls `pdf::encode_carrying`, `crates/engine/src/cmd/fileio/save.rs`), so a PDF opened in Illustrator is expected to split the same way; not tried. The project owner judged that this is not a bug of VectorCraft.

### The legacy `.ai` (Illustrator 7.0)

The project owner pointed to the Illustrator 7 format, the one Adobe published. VectorCraft writes it (`aiVersion`, `crates/eps/src/legacy_ai.rs`), with type as text objects and paragraphs, but, by its own comment, only what the published specification documents: fonts are re-encoded to Windows-1252, type with characters outside Windows Latin-1 is written as outlines, transparency is written opaque, and there is one artboard. The project owner noted that Illustrator 7 had a Japanese version, so the outlines are VectorCraft's choice, not a limit of the format. Whether the published specification documents Japanese text was not checked: the server PRONOM links to (`mercator.elte.hu`) didn't answer twice. ArtServer still refuses `aiVersion` other than `pdf` (design policy section 4.6).

### What was done

- `README.md` and `README.ja.md` (Known limitations): Illustrator splits the texts of an exported `.ai`, one text per line and per stretch of one style, because it reads the PDF part; PDF is expected to do the same (not checked); ArtServer and VectorCraft open the file with each text whole.
- Not reported to VectorCraft.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: whether to ask VectorCraft to write Japanese text in the legacy `.ai`; process isolation

## 2026-10-25 Japanese text in the legacy `.ai`: not asked of VectorCraft

The project owner decided not to ask VectorCraft to write Japanese text as text in the legacy `.ai` (the entry before). ArtServer keeps writing only the PDF-compatible `.ai`.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: process isolation

## 2026-10-25 EPS from VectorCraft: all type as outlines

The project owner asked whether EPS would keep text editable in Illustrator. VectorCraft v0.16.0 doesn't save EPS: Save As offers `.vectorcraft`, template, PDF, SVG, SVGZ and `.ai` (`SAVE_FORMATS`, `crates/engine/src/cmd/fileio/save.rs`). EPS is an export, in the format list of File › Export › Export As… (`crates/ui-egui/src/dialogs/export_as.rs`: every writable format but `.vectorcraft` and `.ai`), followed by EPS Options. Its code (`crates/engine/src/cmd/fileio/eps.rs`) says that type is always written as outlines, transparency is flattened, and the native document rides along in comments for reopening in VectorCraft. The project owner exported EPS from the desktop app (0.16.0): every text came out as outlines.

For text to edit in Illustrator, then:

| Format | Text in Illustrator | In ArtServer |
|---|---|---|
| PDF-compatible `.ai` | Text, split per line and per stretch of one style (the entry above) | Exported |
| EPS | Outlines | Closed (design policy section 4.7, 2026-10-19) |
| Legacy `.ai` (Illustrator 7.0) | Latin text as text; Japanese as outlines | Closed (`aiVersion` other than `pdf` refused) |

The PDF-compatible `.ai` stays the best of these, and the project owner closed the topic there. SVG opened in Illustrator was not tried for text splitting; the README already sends Illustrator users to `.ai` because of the font warning.

### Next steps

1. Follow #4128; when a release has the fix, update and check in the desktop app that text with no font style named opens without a notice
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not decided: process isolation

## 2026-12-06 VectorCraft v0.25.2 read against v0.16.0 (nothing changed)

### Policy

Six weeks after the entry before, the project owner asked where the work stood, whether to follow VectorCraft, and then for the latest source to be read. Everything here comes from reading the source of the tags `v0.16.0` and `v0.25.2` in a clone of storytold/vectorcraft, and of craft-libs at `052344f`; nothing was built and nothing in ArtServer changed. Counts made by scripts reading the source are approximate.

### Where things stood

| Item | State |
|---|---|
| ArtServer | `main` at `5052917`, the same as `origin/main`, no uncommitted changes; still on VectorCraft v0.16.0 |
| GitHub | No issues or pull requests; 0 open Dependabot alerts; 0 open secret scanning alerts; the last CI run (40191330958) succeeded |
| storytold/vectorcraft#4128 | Closed on 2026-10-26: `311b343` (PR #4250). First released in v0.18.0 (2026-10-28) |
| VectorCraft releases | The latest is v0.25.2 (`b8e28a9f71e78638233896dab6fd709b423c83e5`, 2026-12-03): 13 releases after v0.16.0 (v0.17.0 to v0.25.2), 9,359 commits without merges. `main` has gone on since |

### ArtServer's code

What ArtServer calls in VectorCraft, compared between the two tags:

| Item | v0.25.2 |
|---|---|
| `Backend` (`call`, `has_ui`, `describe`) | Same |
| `call_tool`, `tool_definitions`, `ToolResult` (`content`, `is_error`) | Same. The tool code is split into `crates/mcp/src/tools/` (`definitions.rs`, `dispatch.rs`, `handlers.rs`) |
| `Session::execute`, `Session::check_params`, `steps::resolve`, `find_command`, `file_access::AutomationRoots::new`, `file_access::confine`, `cancel` (from `vectorcraft-doc`) | Same signatures. `find_command` also finds the commands of installed plug-ins |
| `FontDb::global`, `with_font_dirs`, `families`, `scan_in_background`, `set_user_font_dirs`, `set_default_threads` | Same, moved within their crates |
| `vectorcraft_format::sniff` | Same form, now re-exported from craft-libs' `vectorcraft-format` |
| The allowlist | All 626 ids are in the engine's source: 616 as `cmd!` declarations, and the 10 `edit.colors.*` declared in `crates/engine/src/cmd/colorcmds.rs` another way. None was removed. ArtServer's test that every allowlisted id exists checks this at runtime |
| The 16 VectorCraft tools ArtServer exposes | All there. The top-level arguments are the same, except `anchors` added to `draw_shape` and `traceViews` to `render_preview`. The new tool `answer_dialog` is for the desktop app and isn't on ArtServer's list |
| Commands the tools' code names | All on the allowlist. Backend methods new since v0.16.0: `document.json` and `app.export` (called only by upstream's `Headless` backend and its MCP resources) and `ui.dialog.*` (the desktop app) |
| `rust-version` | 1.95, unchanged |

- `traceViews`: `GuardedBackend::render` (`src/backend.rs`) passes only `scale` and `artboard`, so a preview asked for with `traceViews` comes back without them, and the AI isn't told.
- Unknown arguments: since `74863fa` (2026-11-05, first released in v0.23.0), `Session::execute` refuses keys a command doesn't name in every build; in v0.16.0 that check ran only in tests (`#[cfg(test)]`). From then on, the check in `execute_checked` (`src/engine_host.rs`), added for that reason, repeats the engine's.
- #4128: `text.create` (`crates/engine/src/cmd/create.rs:1115`) and `text.setStyle` (`crates/engine/src/cmd/typecmd.rs:1011`) take the family's closest style when the family lacks the one kept.

### Security

- Upstream made 17 commits whose subjects start with "Security" from 2026-10-23 to 2026-10-25, first released in v0.17.0 (2026-10-25) and v0.18.0. Among them: bounds for text layout, shaping, font names and embedding (#3880); budgets for building the document model (live art, clipping, placed documents, path reading, native entries); which paths may be read and written for stored paths, linked files, placed documents, font folders, recovery areas and atomic saves; bounds for rendering and PDF export; EPS and legacy Illustrator bounds (#3883); document model bounds (#3888). ArtServer opens uploaded files with the engine, so these apply to it.
- New readers in the engine: HEIC and HEIF (`heic-rs`, feature `heif`, on by default), JPEG XL (`jxl-oxide`), TIFF, PSD (`craft-psd`) and CorelDRAW (`craft-cdr`, `cfb`). Uploads take only PDF, SVG, PNG, JPEG and `.vectorcraft`, told from the first bytes, so a file in one of these formats doesn't reach them directly. Whether an image embedded in a `.vectorcraft` or an SVG can reach them was not checked.
- JavaScript: VectorCraft has its own interpreter (`crates/js`). Scripts start only from `script.run` and `script.startup.run` (`crates/engine/src/cmd/scripts.rs`), closed like every `script.*` command.
- Plug-ins: `Session::new` sets no plug-in folder (`crates/engine/src/session/documents.rs:111`), so none load; `plugin.*` is closed.
- Processes and network: the only process started in the crates read is `/usr/sbin/sysctl -n hw.memsize` on macOS, to read the memory size (`physical_memory`, `crates/render/src/images.rs`). They hold no network code; the client `vectorcraft-mcp` uses to reach the desktop app moved to craft-libs (`craft` with the feature `automation`), and ArtServer doesn't use it.
- Path keys: the engine's own list (`FILE_KEYS` in `crates/engine/src/cmd/plugin_call.rs`, used by `file_access::is_path_key`) has `dir`, `directory`, `sourceFolder`, `diffPath`, `fontsFolder`, `pluginsFolder`, `recoveryFolder` and `templatesFolder`, which `PATH_KEYS` in `src/policy.rs` lacks (`PATH_KEYS` has `destination`, which the engine's list lacks). A script listing the commands whose parameter descriptions name any of these keys found only `path`, `paths`, `file` and `files` among the allowlisted ones; the other keys belong to closed commands (`document.compare`, `prefs.*`, `plugin.*`). The engine's folder limits apply in any case.

### New commands

- 796 ids in v0.16.0 and 1,101 in v0.25.2: 305 added, none removed; 62 namespaces became 69. Counted from the `cmd!` declarations and the macro of the character and paragraph styles, so ids declared another way (such as `edit.colors.*`) are missed; the runtime count of 2026-10-19 was 779, at v0.13.1.
- The most new ids: `addon` 97 (add-ons built into the engine), `object` 23, `text` 19, `symbol` 14, `type` 13, `select` 11, `script` 10, `plugin` 8, `document` 8, `brush` 8.
- All stay closed until classified, and the update doesn't need them classified.

### Dependencies and licenses

- `[patch.crates-io]`: upstream's has 22 entries (4 in v0.16.0), at craft-libs `052344f` (was `ca50d63`). New ones ArtServer needs at least: `hayro-cmap`, `hayro-postscript` and `linesweeper`. Most of the rest are egui and winit for the desktop app.
- New dependencies of `vectorcraft-engine`: `cfb`, `chrono`, `craft-cdr`, `craft-codepage`, `craft-doc`, `craft-image-codecs`, `craft-proof`, `craft-psd`, `craft-xml`, `encoding_rs`, `heic-rs`, `jxl-color`, `jxl-grid`, `jxl-oxide`, `tiff`, `vectorcraft-apischema`, `vectorcraft-js` and `vectorcraft-three-d`; `roxmltree` left. `vectorcraft-mcp` gained `craft` (`automation`) and `craft-image-codecs`, and `vectorcraft-text` gained `craft` (`font-catalog-system`).
- Licenses, read from the crates in the local registry cache at the versions of upstream's `Cargo.lock`: `heic-rs` 0.1.4 MIT OR Apache-2.0, `cfb` 0.15.0 MIT, `jxl-oxide` 0.12.6 MIT OR Apache-2.0, `tiff` 0.11.3 MIT, `encoding_rs` 0.8.42 (Apache-2.0 OR MIT) AND BSD-3-Clause: all inside `deny.toml`'s list. Not checked: `jxl-color`, `jxl-grid`, and the license files of the new craft-libs crates (`about.toml` may need `clarify` entries).
- Size: in upstream's `Cargo.lock`, the crates reachable from the five ArtServer uses, counted by name, were 259 at v0.16.0 (ArtServer's own `Cargo.lock` has 387 names in 405 packages) and are 836 at v0.25.2, egui, winit and wgpu among them, through `vectorcraft-text` → `craft`. But the lock merges the features of the whole workspace (the desktop app turns on `craft`'s `ui`), and by what was read the features the five crates turn on (`font-catalog-system`, and `automation` with `keymap`) don't require the GUI crates. What ArtServer would build is for `cargo tree` to tell, which needs the dependencies downloaded.

### Known limitations in the README

- SVG export still adds a generic family (`generic_fallback`, `crates/svg/src/css.rs:91`), so the note on Illustrator's font warning stands.
- The `.ai` writer still writes none of Illustrator's own data (`AIPrivateData`), so the note on Illustrator splitting texts stands.

### Commands run and results

| Command | Result |
|---|---|
| `git ls-remote --tags origin` (storytold/vectorcraft) | The latest release is v0.25.2 |
| `gh issue view 4128 -R storytold/vectorcraft`; `gh api` for the Dependabot and secret scanning alerts; `gh run list` | As in the first table |
| `git log`, `git show`, `git grep` and `git diff` between the two tags | As above |
| Scripts reading the two tags' source and upstream's `Cargo.lock` (outside the repository, not kept) | The counts above |

### Next steps

1. Decide before the update: keep or drop the check of unknown arguments in `execute_checked`; whether `PATH_KEYS` follows the engine's list; keep or turn off `heif`; what `render_preview` does with `traceViews`; which new commands to open (can wait)
2. Update to v0.25.2: the five revs in `Cargo.toml`, `[patch.crates-io]`, the license notices, `cargo tree`, the tests, the CI, a check from Claude Code, and #4128 in the desktop app
3. Not decided: process isolation

## 2026-12-06 The working folder moved to ArtServerWork

- At the project owner's decision, the repository moved to `~/MyTasks/RoundShape/ArtServerWork/ArtServer`, with reference clones beside it: `vectorcraft` (storytold/vectorcraft, all history and tags; `main` at `b1123c1808` when cloned) and `craft-libs` (storytold/craft-libs; `main` at `c7008e7c7`). The clone of Phase 0, `~/MyTasks/RoundShape/vectorcraft`, no longer existed. `docs/DEVELOPMENT_PLAN.md` and the entries above keep the paths of their time.
- Claude Code's local MCP registration belongs to the folder, so the project owner registered `artserver` again in the new folder with the README's command; the URL and the token are the same as before.
- `target/` holds absolute paths, so the next build starts from scratch.

## 2026-12-06 Updated to VectorCraft v0.25.2

### Policy

The project owner asked for the update the entry of 2026-12-06 above prepared, and allowed the builds, the tests, clippy, `cargo fmt --check`, `cargo deny check` and `cargo about generate` within it, starting from `cargo clean`. The open questions of that entry were not asked first. The defaults below were taken and reported, for the project owner to overturn:

- The check of unknown arguments in `execute_checked` stays, though the engine now makes it too.
- `PATH_KEYS` (`src/policy.rs`) stays as it is. The engine's extra keys belong to closed commands.
- `heif` stays on.
- `render_preview` still passes only `scale` and `artboard`, so `traceViews` is dropped without a word to the AI.
- The 305 new commands stay closed, and the allowlist keeps its 626 ids (design policy section 4.7).

### What changed

| Item | Details |
|---|---|
| `Cargo.toml` | The five VectorCraft revs to v0.25.2 (`b8e28a9`). The profile copied again from upstream's workspace (v0.25.2 `Cargo.toml:181-193`), with no debug info for dependencies and line tables for ArtServer, so panics and backtraces name file and line. `[patch.crates-io]`: craft-libs `052344f` (was `ca50d63`) for hayro-syntax, hayro-interpret, hayro-jbig2 and krilla, and the new hayro-cmap, hayro-postscript and linesweeper. Also new is VectorCraft's fork of egui (`storytold/egui` `8358d9a`), for ecolor and emath, which craft-libs' craft-theme and craft-behavior use. Upstream's entries for egui and winit, for its desktop app, were not copied |
| `Cargo.lock` | 405 → 600 packages. Versions already in the lock were kept and only the new crates resolved, as at v0.16.0, so 76 crates.io versions differ from upstream's lock (40 at v0.16.0). The new VectorCraft needs newer unicode-normalization (0.1.26), roxmltree (0.21.2) and rustix (1.1.6), so these moved. wasmi, wasmi_core, wasmi_ir and wasmi_collections 2.0.0, a yanked version, → 2.0.3, as in upstream's lock. The lock has no egui, winit or wgpu, which answers the question of the entry above |
| `tests/pdf_backend.rs` | `PATCHED` gains hayro-cmap and hayro-postscript, the same list as upstream's `xtask/src/pdf_deps.rs` |
| `deny.toml` | `allow-git` gains `https://github.com/storytold/egui`. ISC is allowed, for libloading (Linux only; fontique loads fontconfig through it, under craft-libs' craft-font-catalog) |
| `about.toml` | ISC accepted. `clarify` entries pointing at license files in the repositories: 24 vectorcraft-* crates (the new vectorcraft-apischema and vectorcraft-js among them), 42 craft-libs crates (craft-platform's `LICENSE-MIT`; craft-cdr also its `LICENSE-kaitai.txt`), ecolor, emath and accesskit. Before this, cargo about had put the craft-libs crates under the generic MIT text, with no copyright line |
| `about.hbs`, `THIRD_PARTY_NOTICES.md` | VectorCraft v0.25.2 with its commit. The craft-libs section (`052344f`) now covers the craft crates as well as the patched ones, with craft-cms's ICC profiles (CC0), craft-i18n's CLDR 48.2.1 / ICU 78.1 data (Unicode-3.0), craft-proof's Moby word list (public domain) and craft-image-codecs' X11 color names. New sections: zune-inflate (no license file in the crate; from its repository), the Indic hyphenation patterns (MIT, Santhosh Thottingal), Fogra's terms for FOGRA51/52, and X.Org's notice for the X11 color names. ArtServer is built without `CRAFT_FONTS_DIR`, so vectorcraft-text embeds none of the craft-fonts faces, and the notices say so |
| `docs/design-policy.md`, `docs/architecture.md` | The referenced commit, `[patch.crates-io]`, the profile, the new commands (section 4.7), the notices (chapter 9), the revisions |

### Commands run and results

| Command | Result |
|---|---|
| `cargo clean`, then `cargo build --locked` | Succeeded in 3m 23s (456 crates compiled), after the three crates above moved |
| `cargo test --locked` | All 85 passed (58 unit, 25 E2E, 2 for the PDF backend), `every_allowed_command_exists_in_the_engine` among them |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | The new `PATCHED` on one line was too long. Written as one entry per line, then it passed |
| `cargo deny check` | licenses (once ISC was allowed), bans and sources ok. advisories failed. Already there before the update (the same check run on the code before it): rmcp 3.5.1's RUSTSEC-2026-0457, -0461 and -0462, and chrono's RUSTSEC-2026-0543 (unmaintained). New: zbus_names, zvariant and zvariant_derive (RUSTSEC-2026-0371, -0370, -0372; unmaintained). A warning that pin-project-lite's version is yanked: it was there before, and upstream's lock has the same version |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Checked with the running server

The project owner restarted ArtServer from the new build. It was driven by MCP over HTTP by hand, with a script outside the repository that doesn't print the token. `/healthz` answered. `tools/list` gave 25 tools, with `anchors` on `draw_shape` and `traceViews` on `render_preview`. A session, a document, a rectangle, text, exports to `.vectorcraft`, `.ai` and SVG, and closing the session all went through without errors.

#4128: text with `font` "Hiragino Sans" and no font style stored the font style "W4", one the family has (v0.16.0 stored "Regular"). The `.ai` embeds HiraginoSans-W4. The patch of 2026-10-25 had given W3, a variation the project owner accepts (that entry). The project owner opened `~/Desktop/artserver-output/issue-4128-check.vectorcraft` in the desktop app: no Missing Fonts notice, and the Character panel's font style showed W4. #4128 is fixed in ArtServer.

### Not checked

- From Claude Code: the Claude Code of this work wasn't started in the ArtServer folder, so `artserver` wasn't connected
- The Windows build (by hand)
- Whether upstream's security fixes change the memory use that the stress tests of 2026-10-21 found
- objc2 (new, macOS only): the license in its repository says its crates are derived from Apple's SDKs and that it is unclear whether distributing such derived works is allowed. The crates carry ordinary SPDX ids (MIT, or Zlib OR Apache-2.0 OR MIT). Noted, nothing done

## 2026-12-06 cargo deny: unmaintained notices ignored with reasons

The project owner decided to list the four unmaintained notices in `deny.toml`'s `[advisories] ignore`, each with its reason:

- chrono (RUSTSEC-2026-0543): through craft-libs' craft-i18n, with no maintained version to move to
- zbus_names, zvariant and zvariant_derive (RUSTSEC-2026-0371, -0370, -0372): merged into zbus 6. Linux only, through vectorcraft-engine's keyring store (zbus-secret-service-keyring-store → secret-service → zbus 5)

None is a vulnerability, and ArtServer can't remove them. rmcp's vulnerabilities were not ignored, and `cargo deny check` then failed only on those three. The CI doesn't run `cargo deny`.

The update (`ebefa15`) and this (`fa41338`) were pushed together. The Linux CI of `fa41338` (run 47650887818, `cargo check`) succeeded in 7m 27s.

## 2026-12-06 rmcp 3.9

### Policy

The project owner asked for rmcp to move to the 3.9 series, apart from the update, and allowed the same commands within it, without `cargo clean`. Only ArtServer uses rmcp; VectorCraft doesn't. rmcp's release notes for 3.6.0 to 3.9.0 (GitHub releases of modelcontextprotocol/rust-sdk) were read first. What touches ArtServer: from 3.6, a POST other than `initialize` without a session gets 400, and rmcp and rmcp-macros ship a LICENSE; in 3.9, HTTP media types and Accept quality values are matched explicitly, and a tool's outputSchema is generated another way. The fixes: RUSTSEC-2026-0461 in 3.6, -0457 in 3.7, -0462 in 3.9.

### What changed

| Item | Details |
|---|---|
| `Cargo.toml` | rmcp `~3.5` → `~3.9`, in the dependencies and the dev-dependencies |
| `Cargo.lock` | rmcp and rmcp-macros 3.5.1 → 3.9.0. `cargo update -p rmcp -p rmcp-macros` took rmcp-macros to 3.12.1, and it was set back to 3.9.0 to match rmcp. No other version moved. rmcp now lists libc and sha2 0.11.3. errno, quinn-udp, rustix, rustls-platform-verifier, tempfile and winapi-util now point at windows-sys 0.61.2 instead of 0.52.0 (Windows only). All of these were already in the lock |
| `about.toml`, `THIRD_PARTY_NOTICES.md` | rmcp's new LICENSE says the MCP project is moving from MIT to Apache-2.0, and that contributions whose authors haven't agreed to relicense stay under MIT. The file holds that note and the Apache-2.0 text, the MIT text with "Copyright (c) 2024-2025 Model Context Protocol a Series of LF Projects, LLC.", and a pointer to CC-BY-4.0 for documentation, which isn't in the binary. cargo about had listed rmcp under the generic Apache-2.0 text (3.5.1 shipped no license file). `clarify` entries for rmcp and rmcp-macros (`Apache-2.0 AND MIT`) cut out the two parts with `start` and `end`, so the notices carry both. The checksum is that of the part cut out, the end string included |
| `docs/design-policy.md`, `docs/architecture.md` | The 3.9 series (section 4.4, 13.2 #1). In chapter 9, how `cargo deny`'s advisories are handled, and rmcp's MIT notice. The revisions |

### Commands run and results

| Command | Result |
|---|---|
| `cargo update -p rmcp -p rmcp-macros`, then `cargo update -p rmcp-macros --precise 3.9.0` | As above |
| `cargo build --locked` | Succeeded in 2m 01s, no warnings |
| `cargo test --locked` | All 85 passed. The E2E tests of what design policy section 4.4 leaves to rmcp still pass: 403 for a Host or Origin that isn't allowed, 413 for a body over the limit, the clients of 2025-06-18 and 2025-11-25, and the headers and `_meta` of 2026-07-28 |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | No changes |
| `cargo deny check` | advisories, bans, licenses and sources ok, with only the warning on pin-project-lite |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

Committed as `eaee003` and pushed. The Linux CI (run 47652267040) succeeded. The ArtServer still running is the build before this change.

rmcp 3.10 to 3.12.1 are out too. They were not read, and the project owner asked for the 3.9 series.

### Next steps

1. The project owner restarts ArtServer from the new build, and checks it from a Claude Code started in the ArtServer folder
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
4. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation
5. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) can be deleted on the project owner's word

## 2026-12-06 Checked from Claude Code with rmcp 3.9

### Where things stood

ArtServer was running from the build with rmcp 3.9: the process started at 22:06:40, from `target/debug/artserver` built at 21:52:52, after `Cargo.toml` and `Cargo.lock` moved to rmcp 3.9 (21:48–21:49). The only rmcp source paths in that binary are rmcp-3.9.0. Claude Code ran in the ArtServer folder, with `artserver` set up there as an HTTP server (`http://127.0.0.1:8471/mcp`). This is the check from Claude Code that the entries above left undone.

The project owner asked for a 400×300 pt document with 「rmcp 3.9 の確認」 in Hiragino Kaku Gothic and a blue circle below it, a preview, an `.ai` export saved to `~/Desktop/artserver-output/rmcp39-check.ai`, and then closing the session.

### Tools called and results

| Tool | Result |
|---|---|
| `session_create` | A session |
| `document_new` | 400×300 pt, one artboard |
| `list_fonts` | `query` "ヒラギノ" found no family. `query` "Hiragino" found 10, among them Hiragino Kaku Gothic Pro, ProN, Std and StdN, with `bundled` empty. Hiragino Kaku Gothic ProN was used |
| `add_text` | 「rmcp 3.9 の確認」, 28 pt, black, point type with `justify` center at x 200, baseline y 80. Its bounds (x 90.7, width 218.6) are centred on the artboard |
| `draw_shape` | An ellipse, 120×120 pt at (140, 120), fill #1E64DC, stroke none |
| `render_preview` | As asked: the text, and the circle below it |
| `doc_inspect` | The two objects as above, colour mode RGB |
| `export_document` (`ai`) | 14,181 bytes, no warnings, as a download URL. `curl` saved it to `~/Desktop/artserver-output/rmcp39-check.ai`, at the same size. The file starts with `%PDF-1.7` and embeds a subset of HiraKakuProN-W3 |
| `session_close` | Closed |

No tool returned an error. Claude Code's MCP client worked with rmcp 3.9.

### Not checked

- `rmcp39-check.ai` opened in Illustrator or in the VectorCraft desktop app
- Why `list_fonts` found nothing for "ヒラギノ": the families are listed under their English names. Not looked into

### Next steps

1. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
2. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
3. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` should find a family by its Japanese name
4. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word

## 2026-12-06 Why `list_fonts` finds nothing for "ヒラギノ"

The project owner asked why, after the check above. Read in ArtServer's code and in VectorCraft v0.25.2 (`b8e28a9`), then tried on the running server. Nothing was changed. When the project owner asked how sure the cause was, where the names are read from the fonts was also read, in VectorCraft and in craft-libs `052344f` (the commit `Cargo.lock` builds craft-font-catalog from).

### Cause

`list_fonts`' `query` looks only at English family names, so a query in Japanese never matches. It is how ArtServer filters, not a bug in VectorCraft.

- `list_fonts` takes its families from `text.fontList` (`src/tools.rs:548`). VectorCraft documents that list as English names only (`crates/engine/src/cmd/fonts.rs:52`: "each the family's English (canonical) name … Show Font Names in English only changes the UI menu labels, not this list"). `font_list` returns `menu_family_list()` (`fonts.rs:1248`)
- The code agrees with that description. `FontDb::family_list` (`crates/text/src/fontdb/db.rs:165-181`), which `menu_family_list` is built from, takes each loaded face's `family` and the families of craft-libs' font catalog, which lists each face's `family` (craft-libs `crates/font-catalog/src/catalog.rs:183-188`). Both are read from a font's name table with `english_or_first()`, the English record if there is one, else the first (VectorCraft `crates/text/src/fontdb/names.rs:92`, called at `crates/text/src/fontdb/traits.rs:476`; craft-libs `crates/font-catalog/src/scan.rs:205`, called at `scan.rs:259`). A font's names in other languages are kept apart (craft-libs' `localized_families`, `scan.rs:271-276`), and the same name records, normalized, become the catalog's aliases for name lookup (`scan.rs:277`, `catalog.rs:190-198`). They are not in the list
- ArtServer keeps the families whose lowercased name contains the lowercased `query` (`src/tools.rs:562-563`). It has done so since `cfd7855` (2026-10-18). Neither the README nor the tool's description says the names are English

### What VectorCraft knows of Japanese names

- A face keeps its non-English family name, `native_family` (`crates/text/src/fontdb/face.rs:170`). `FontDb::family_display_name(family, english)` (`crates/text/src/fontdb/db.rs:231`) gives it, for installed families too. Only the desktop app's font menus call it (`crates/ui-egui/src/menus/submenus.rs:84`)
- `FontDb::canonical` (`crates/text/src/fontdb/lookup.rs:100`) turns any of a family's names, in any language, into its English name, as long as the whole name matches (case and anything but letters and digits ignored). A part of a name doesn't match

### Tried on the running server

| Call | Result |
|---|---|
| `list_fonts` with `query` "ヒラギノ" | No family (the check above) |
| `list_fonts` with `family` "ヒラギノ角ゴ ProN" | Found: styles W3 and W6, `bundled` false |
| `list_fonts` with `family` "ヒラギノ" | Error: font family `ヒラギノ` is not available |

The session was closed.

### Where it hurts

Asked for a font by its Japanese name, the AI searches `query` in Japanese, finds nothing, and may take the font as missing: it picks another, or tells the person the server lacks it. With Hiragino the AI knows the English name and can search again, as it did above. With a Japanese font whose English name the AI doesn't know, a font the server has goes unused.

### What Claude suggested (not decided)

Let `query` match the Japanese names as well, through `family_display_name`, and still return the English names. ArtServer already uses `FontDb`, so VectorCraft needn't change. Not checked: what it costs to look up the names of every family (macOS has hundreds), and whether it reads font files. Whether to return the Japanese name alongside is the project owner's to decide.

### Noticed on the way (effect not checked)

With `family` "ヒラギノ角ゴ ProN", the reply's `family` is the name as given, not the English name. `font_list` means to answer with the font's own name (comment at `fonts.rs:1228`), but finds it only by comparing with the English names, ignoring ASCII case, so a Japanese name comes back unchanged. Which name a document stores when the AI then gives this one to `add_text` was not checked.

### Next steps

1. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
2. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
3. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts`' `query` should match Japanese names (above), and whether to return them
4. Not checked: the cost of looking up the Japanese names; which name a document stores for a font given by its Japanese name
5. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word

## 2026-12-06 `list_fonts` finds families by their names in other languages

### Policy

The project owner asked for `list_fonts` to find families by their Japanese names (the entry above), and allowed `cargo build`, `cargo test`, clippy and `cargo fmt --check`. The list still gives the English names, which `add_text` and the text styles take. Whether to return the names in other languages as well was left undecided, so it wasn't done.

### How

The entry above suggested `FontDb::family_display_name`. It gives one name per family, the first record that isn't English, so a family named in several languages would be found by only one of them. Instead, ArtServer reads every face of VectorCraft's font catalog (`FontDb::global().catalog().faces()`) and takes all of each family's `localized_families`. The catalog read those names from the fonts' name tables when it scanned the fonts, so a query reads no font file. It goes over the catalog's faces once per query, off the async threads. Not timed.

### What changed

| Item | Details |
|---|---|
| `src/fonts.rs` | `other_language_names`: each family's names in other languages, by its name in lower case, from the font catalog. `matches_query`: whether the query occurs in the English name or in one of the other names, ignoring case. The module's comment now covers both things `list_fonts` adds to VectorCraft's list |
| `src/tools.rs` | `list_fonts` filters with those two when `query` is given. The tool's description says the families are listed by their English names and that `query` also matches their names in other languages; `query`'s own description gives ヒラギノ as an example |
| `README.md` | The row of `list_fonts` |
| `docs/design-policy.md` | The revisions, and a note in section 7.4: why, where the names come from, and what is not decided |
| Tests (`src/fonts.rs`) | `matches_query` by the English name, by a Japanese name, and not by an unrelated one. On macOS only: the catalog gives Hiragino Sans' Japanese name, ヒラギノ角ゴシック. The Linux CI doesn't run it |

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --locked` | Succeeded in 5.4s, no warnings |
| `cargo test --locked` | All 87 passed (60 unit, 25 E2E, 2 for the PDF backend), the two new ones among them |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | No changes |

### Checked with the running server

The project owner restarted ArtServer (started 22:34:35, from the build of 22:32:44, which holds the change). Claude Code called it again without reconnecting: ArtServer keeps no MCP session.

| `query` | Families |
|---|---|
| ヒラギノ | The same 10 as for "Hiragino" (none before the change) |
| 明朝 | Hiragino Mincho Pro, Hiragino Mincho ProN |
| 角ゴ | Hiragino Kaku Gothic Pro, ProN, Std and StdN, Hiragino Sans, Hiragino Sans GB |
| ゴシック | Hiragino Sans (its Japanese name is ヒラギノ角ゴシック) |
| inter | Inter, SignPainter. SignPainter's English name holds "inter"; the result was the same before the change |

The session was closed. The tools' new descriptions reach Claude Code's AI only after `/exit` and `claude -c`, so this session's AI still saw the old ones.

### Committed

Committed as `f41173e` and pushed. The Linux CI (run 47656318434, `cargo check --locked`) succeeded in 25s: the cache of the dependencies, from the run of `eaee003`, was restored in 17s, and the check took 4s. The CI doesn't run the tests, and its check doesn't compile them, so the macOS-only test is not involved.

### Not changed

- With `family` given a Japanese name, the reply's `family` is still the name as given, not the English name (the entry above). Not part of this request

### Next steps

1. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
2. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
3. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well
4. Not checked: which name a document stores for a font given by its Japanese name
5. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word

## 2026-12-06 A font given by its Japanese name is stored by that name

The project owner asked which name a document stores when a font is given by its Japanese name (left unchecked above). Read in VectorCraft v0.25.2 (`b8e28a9`), then tried on the running server. Nothing was changed.

### What is stored

The name as given: it isn't turned into the English name. `add_text` passes `font` to `text.create` unchanged, and `text.create` puts it in the character style as it is (`crates/engine/src/cmd/create.rs:1108` in `new_type_style`: `style.font_family = f.to_string()`).

### Tried on the running server

Text set with `font` "ヒラギノ角ゴ ProN", and the same text with "Hiragino Kaku Gothic ProN", each in a document of its own and both in one.

| Where | Given in Japanese | Given in English |
|---|---|---|
| The document (`document.node`) | `ヒラギノ角ゴ ProN`, style W3 | `Hiragino Kaku Gothic ProN`, style W3 |
| `.vectorcraft` | `ヒラギノ角ゴ ProN` | `Hiragino Kaku Gothic ProN` |
| SVG's `font-family` | `'ヒラギノ角ゴ ProN', sans-serif` | `'Hiragino Kaku Gothic ProN', sans-serif` |
| `.ai`, the PDF's embedded font | HiraKakuProN-W3 | HiraKakuProN-W3 |
| `.ai`, the editing data for Illustrator: the font in its text document | `ヒラギノ角ゴ ProN-W3` | `HiraKakuProN-W3` |
| `.ai` export's warnings | `TYPE_ATTRIBUTES` ("attributes of type other than its font, size, … are left out of the editing data for other apps") | None |
| `text.fonts` | Two entries for the one face when both are in a document, each resolved to Hiragino Kaku Gothic ProN W3, `status` exact | |

Both draw in Hiragino Kaku Gothic ProN W3, and `text.missingFonts` found none. The warning came with the same text given in Japanese and not with it given in English, so it is the font name that raises it. The `.ai`'s editing data was read by taking the stream after `%AI24_ZStandard_Data` (zstd), then the ASCII85 text document after `/AI11TextDocument`. The files are in the session's scratchpad, not kept.

### Why the `.ai` differs

Since v0.25.2 the `.ai` holds editing data for Illustrator (`%%Creator: VectorCraft, editing data for Illustrator`, `crates/eps/src/ai_editing.rs:262`). Its writer names a font by the installed face's PostScript name only when the face's family is the style's family exactly (`crates/eps/src/ai_editing/writer/texts.rs:623` in `font_name`). The face's family is the English name, so a Japanese name falls back to `family-style`. `font_kept` (`texts.rs:681-689`) compares the family read back from that record with the style's family in the same way, finds them different, and the writer warns with `TYPE_ATTRIBUTES` (`crates/eps/src/ai_editing/writer.rs:1654`). By that code, only the spelling of the font differs; the warning names much more.

### Where it hurts

- Opening the `.ai` in Illustrator: its editing data names the font `ヒラギノ角ゴ ProN-W3`, not a PostScript name, so Illustrator may not find the font and set the text in another. Not checked in Illustrator
- The warning reads as if underline, kerning, styles and more were lost, so the AI or a person can take it wrongly
- The SVG names the font in Japanese. Whether other apps take that name was not checked
- Nothing tells the AI: `add_text` returns no warning, and the text draws right. The AI usually takes the English names `list_fonts` gives, but may pass a name a person gave it in Japanese

### What Claude suggested (not decided)

The cause is in VectorCraft: it stores the name as given, while its own `.ai` writer expects the English name. VectorCraft already has `FontDb::canonical`, which turns any of a family's names into its English one, so the commands that take a font (`text.create`, `text.setStyle` and the like) could store that. If the project owner reports it to VectorCraft, Claude drafts where to send it and what to write. Doing it in ArtServer would mean changing every way in that takes a font (`add_text`, `text.setStyle`, `text.setRangeStyle`, character styles), a way around rather than a fix.

### Noticed on the way (not checked)

`export_document`'s description (`src/tools.rs:236`) and the README (`README.md:161`) say Illustrator opens the `.ai` as PDF artwork. The `.ai` of v0.25.2 holds editing data for Illustrator, so that may no longer be so.

### Next steps

1. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
2. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
3. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well; whether to report the stored Japanese name to VectorCraft
4. Not checked: how Illustrator opens an `.ai` of v0.25.2, with a font given in English and in Japanese; whether the descriptions of `export_document` and the README still hold
5. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word

## 2026-12-06 Illustrator: a font given by its Japanese name is missing

### Files

Made on the running server, exported as `.ai` and saved in `~/Desktop/artserver-output/`. Each `.ai` was read back: the PDF embeds HiraKakuProN-W3 in all three, and the editing data for Illustrator names the fonts as below.

| File | Text | Font in the editing data |
|---|---|---|
| `font-name-en.ai` | 「英語名で指定 Hiragino Kaku Gothic ProN」, `font` "Hiragino Kaku Gothic ProN", 18 pt | `HiraKakuProN-W3` |
| `font-name-ja.ai` | 「日本語名で指定 ヒラギノ角ゴ ProN」, `font` "ヒラギノ角ゴ ProN", 18 pt | `ヒラギノ角ゴ ProN-W3` |
| `font-name-both.ai` | Both lines | Both |

The export of `font-name-ja.ai` and `font-name-both.ai` warned with `TYPE_ATTRIBUTES`, that of `font-name-en.ai` with nothing.

### What Illustrator showed

The project owner opened them in Illustrator, on the Mac that runs ArtServer, and sent a screenshot. `font-name-ja.ai` and `font-name-both.ai` opened with the Missing Fonts dialog (環境にないフォント): one font missing, named 「ﾒ0ｮ0ﾎ0ﾒ俺0 ProN-W3」, "replaced with the default font". That is `ヒラギノ角ゴ ProN-W3` garbled: Illustrator doesn't read the Japanese in that field as written. Even read right, it isn't a PostScript name. On the artboard, the Japanese line's Japanese letters showed as boxes with only 「ProN」 readable, highlighted in pink as substituted type. `font-name-en.ai` was not reported with the dialog, taken as having opened without it; the project owner didn't say so in words. The files were not saved (their times are those of the export).

So a font given by its Japanese name makes an `.ai` that Illustrator can't set right, while ArtServer's preview draws it right and `add_text` returns no warning. The cause is in the entry above: VectorCraft stores the name as given, and its `.ai` writer then writes `family-style` instead of the PostScript name. Not checked: other apps reading the `.vectorcraft` or the SVG; VectorCraft resolves the Japanese name and drew it right on the server.

Why the name came garbled was not looked into.

### Not answered yet

- Whether Illustrator opened the text as editable type (the pink highlight suggests it), which would mean `export_document`'s description and the README are out of date for v0.25.2
- Whether `font-name-both.ai`'s English line shows ヒラギノ角ゴ ProN W3 in the Character panel

### What Claude suggested (not decided)

Store the English name whatever name the font is given by, rather than ask people and the AI to give English names: a person asking for 「ヒラギノ角ゴ」 makes the AI pass the Japanese name. Where: report it to VectorCraft (the screenshot shows the effect), or, until VectorCraft fixes it, replace the crate in ArtServer as design policy chapter 8 provides (as was done with `vectorcraft-svg`).

### Next steps

1. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
2. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
3. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well; how to fix the stored Japanese name (report to VectorCraft, a replaced crate in ArtServer, or both)
4. Not answered yet: whether Illustrator opens the text of a v0.25.2 `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line
5. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*.ai` while the Japanese name isn't fixed

## 2026-12-13 Upstream VectorCraft: v0.25.3 and `main`

The project owner asked what to do now that upstream `main` has moved far ahead. Read in the local VectorCraft clone after `git fetch`, which moved only its remote-tracking branches (its own `main` stays at `b1123c1`). Nothing was changed in ArtServer.

| | Commit | Date | Commits after v0.25.2 (`b8e28a9`) |
|---|---|---|---|
| v0.25.3, the latest release | `c390b247d77ec5ee50ac5e2bde6acb41c7fa8b9d` | 2026-12-07 | 4,063 |
| `main` | `2d0d8b0` | 2026-12-12 | 6,694 |

v0.25.3 is on the `release` branch, where `main` is merged in, and is not an ancestor of `main`.

What matters for ArtServer:

- `main` raised `rust-version` from 1.95 to 1.100 and added `rust-toolchain.toml` (channel 1.100.0). The local rustc is 1.99.1, so ArtServer can't build against `main` as it is. v0.25.3 keeps 1.95.
- `[patch.crates-io]`: craft-libs `052344f` → `22334cf` and VectorCraft's egui `8358d9a` → `6efc317` in v0.25.3 (`2fc8cf1` and `131f0f9` in `main`). Moving the pin means copying these; `tests/pdf_backend.rs` checks the craft-libs one.
- The signatures of what ArtServer uses (`call_tool`, `tool_definitions`, `Backend`, `ToolResult`, `Session`, `find_command`, `steps::resolve`, `AutomationRoots`, `CancelToken`, `EngineError`, `set_user_font_dirs`, `set_default_threads`, `sniff`) are the same in v0.25.3 and `main`. In `main`, vectorcraft-mcp's `Backend` gains `ui()`, with a default. Changes in the tools' arguments and behavior don't show this way; the tests check them.

Claude suggested moving to v0.25.3, as design policy chapter 8 follows releases, and not to `main`. Not done yet.

## 2026-12-13 A font given by its Japanese name: reported upstream as #11953

### Before reporting

- No issue or PR on it existed. The project owner's (`roundshape`) are #2873, #4128, #5287, #7417, #8309 and #8310, none on this; a search of the others found none either. Related: #209 (find fonts by any of their names) and #5089 (font menus list fonts' own names).
- `main` (`2d0d8b0`) still stores the name as given, and its `.ai` writer still compares families exactly. The report's line numbers are from `main`: `new_type_style` (`crates/engine/src/cmd/create.rs:1223`), `set_style` (`typecmd.rs:1023` and `:1113`), `CharChange::apply_font` (`textedit.rs:970`), `font_name` (`crates/eps/src/ai_editing/writer/texts.rs:624`; the comparison at `:630`, the fallback to `family-style` at `:649`), `font_kept` (`:688`) and the warning (`crates/eps/src/ai_editing/writer.rs:1695`).
- `FontDb::canonical` (`crates/text/src/fontdb/lookup.rs:102`) is called in `crates/engine/src` only by `text.similarFonts` (`fonts.rs:1286`) and the font sheet (`addons/typetools/font_sheet.rs`), not by the commands that take a font.
- `text.fontList`'s description calls its names "each the family's English (canonical) name for `text.setStyle` and documents", which a Japanese name stored as given goes against.

### Illustrator

The project owner opened `font-name-en.ai` (2026-12-06) in Illustrator 2027: no warning or dialog. On 2026-12-06 this had only been taken from the dialog not being reported. Then `font-name-ja.ai` opened with Missing Fonts (環境にないフォント) as before: one font, 「ﾒ0ｮ0ﾎ0ﾒ俺0 ProN-W3」, 「デフォルトのフォントで置換します。」. Its screenshot is `~/Desktop/artserver-output/font-name-ja-missing-fonts.png`.

### Reported

storytold/vectorcraft#11953, posted by the project owner (2026-12-13 17:07) from Claude's draft: the summary; the steps and results of 2026-12-06 (v0.25.2); the cause, read at `main` `2d0d8b0`; the expected behavior, that the commands that take a font store the family's own name as `FontDb::canonical` gives it, and that comparing canonical names in `font_name` and `font_kept` as well would cover documents that already store another name (not tried); what wasn't checked (character styles, importers, why Illustrator garbles the name); and the related #4128, #209 and #5089. The screenshot was added to the issue afterwards. No labels or comments yet.

ArtServer changes nothing for now. Whether to replace a crate until upstream fixes it is not decided.

### Next steps

1. Update to VectorCraft v0.25.3 (`c390b247d77ec5ee50ac5e2bde6acb41c7fa8b9d`), not `main`: the pin, `[patch.crates-io]` (craft-libs `22334cf`, egui `6efc317`), `Cargo.lock`, the tests, `cargo deny check`, the notices and the docs
2. Follow #11953; when a release has the fix, update and check that a font given by its Japanese name is stored by its English name and that the `.ai` opens in Illustrator without Missing Fonts
3. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
4. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
5. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well; whether to replace a crate in ArtServer until #11953 is fixed
6. Not answered yet: whether Illustrator opens the text of a v0.25.2 `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line of `font-name-both.ai`
7. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*.ai` and `font-name-ja-missing-fonts.png` while #11953 isn't fixed

## 2026-12-13 Updated to VectorCraft v0.25.3

### Policy

The project owner asked for the update of the entry above and allowed the builds, the tests, clippy, `cargo fmt --check`, `cargo deny check` and `cargo about generate` within it (with `cargo fetch` and `cargo tree`), without `cargo clean`. Reading v0.25.2 against v0.25.3 first (in the local clones, `b8e28a9..c390b24` and craft-libs `052344f..22334cf`) found the license question below, which the project owner decided before the notices were written. The defaults of 2026-12-06 stay: the 35 new commands stay closed, and the allowlist keeps its 626 ids.

### Licenses: MPL-2.0 accepted for two crates

v0.25.3 brings in crates that `deny.toml` refused:

| Crate | License | Through |
|---|---|---|
| acadrust 0.6.9 (the DWG reader and writer; storytold's fork, git) | MPL-2.0 | vectorcraft-engine → vectorcraft-cad → craft-dwg |
| option-ext 0.2.0 | MPL-2.0 | craft (the features vectorcraft-mcp turns on) → craft-control → craft-ai-agents → dirs → dirs-sys |
| notify 9.0.0 (the file watcher) | CC0-1.0 | craft → craft-automation → craft-platform |
| webpki-roots 1.0.12 (Mozilla's root certificates) | CDLA-Permissive-2.0 | vectorcraft-engine → craft-font-store → ureq |

None is optional upstream, and all are in upstream `main` too (`2d0d8b0`; craft-libs `main`). Leaving them out would mean replacing craft-dwg and craft-ai-agents with stubs, in two places, after every update. The rule "no MPL" had been written on 2026-10-17 as what static analysis found (design policy chapter 9), and `deny.toml` made it a rule on 2026-10-18; no reason for it was recorded. Claude explained MPL-2.0 (a copyleft per file: used unmodified, ArtServer stays MIT; a binary distribution carries the license text and says where the source is) and what accepting costs. The project owner accepted MPL-2.0, and Claude allowed the four licenses for those crates only (`exceptions` in `deny.toml`), so a new crate under one of them still fails the check. Claude said that its explanation was not legal advice.

### What came in, and what ArtServer runs of it

- Packages: 600 → 649 in `Cargo.lock`, 593 names in the normal build (`cargo tree -e normal --target all`). No egui, winit or wgpu.
- DWG: craft-dwg converts only in a worker process set up with `use_own_worker`, or in process after `allow_in_process` (tests); without either it refuses (`crates/cad/src/dwg.rs`, craft-libs `crates/dwg/README.md`). ArtServer calls neither, and uploads don't take DWG. `export` gained `dwg` and `pict` upstream; `export_document` keeps its five formats.
- Network: craft-font-store (ureq with rustls, ring and webpki-roots) installs language packs (`proof.installPack`). It works only after `packs::use_font_store`, which only upstream's desktop app calls (`apps/vectorcraft/src/prefs_dir.rs`), and downloads only while the person allowed downloads in an app. ArtServer doesn't call it, and `proof.*Pack` are closed.
- The launcher's agents: vectorcraft-mcp now turns on craft's `automation-agents` and `control-agents`, and has `agents.rs` (a TCP client for the open window, through the launcher's connection file). It is reached only through upstream's `LiveBackend`. ArtServer's `GuardedBackend` answers only `engine.execute`, `engine.commands`, `document.inspect`, `document.node` and `ui.render`, and its `has_ui` is false, which the new default `Backend::ui()` returns. The new tool `agent_folders` (craft's `FOLDERS_TOOL`) isn't on ArtServer's list of 16.
- The 16 tools ArtServer publishes: no argument changed. The descriptions of `command_list` (a UI-only id "needs the open window" instead of `--connect`) and `text_wrap` (a type object in `ids` below another is the text to wrap; a `warning` when no area type lies below) changed.
- New commands: 35 ids by the `cmd!` declarations (1,081 → 1,116 by this count, which misses the style macros; none removed), listed in design policy section 4.7. Among them `conceptVector.*` (5, including `providers` and `generate`) and `cut.*` (cutting machines); all closed.
- `rust-version` stays 1.95. The signatures ArtServer calls are the same (the entry above).

### What changed

| Item | Details |
|---|---|
| `Cargo.toml` | The five VectorCraft revs to v0.25.3 (`c390b24`). The profile, unchanged upstream, now at v0.25.3 `Cargo.toml:194-206`. `[patch.crates-io]`: craft-libs `22334cf` (was `052344f`) and storytold/egui `6efc317` (was `8358d9a`); new is craft-libs' `skrifa` (0.44 with a fix to the automatic hinter), because glifo and usvg in ArtServer's build use skrifa 0.44. Upstream's new entries for egui (`epaint` and others) and winit are for its desktop app |
| `Cargo.lock` | Resolved by `cargo fetch` from the lock of v0.25.2: versions already there were kept, only the new crates resolved, and none removed. 50 crates.io names now have a version upstream's lock doesn't (76 at v0.25.2). rustls-webpki 0.103.15 → 0.103.16, as in upstream's lock: it came into the normal build with ureq, and 0.103.15 has RUSTSEC-2026-0382 |
| `tests/pdf_backend.rs` | Unchanged: upstream's `xtask/src/pdf_deps.rs` lists the same crates |
| `deny.toml` | `exceptions` for acadrust and option-ext (MPL-2.0), notify (CC0-1.0) and webpki-roots (CDLA-Permissive-2.0), each with where it comes from; the comment on the allowed licenses says so. `allow-git` gains `https://github.com/storytold/acadrust.git` and `https://github.com/storytold/craft-ai-integrations` (craft-ai-agents, MIT OR Apache-2.0) |
| `about.toml` | The same four licenses accepted for those crates only. `clarify` entries for vectorcraft-cut, the new craft-libs crates (craft-dwg, craft-flags, craft-font-store, craft-geom, craft-pathops, craft-pbr, craft-raster3d, craft-texture) and craft-ai-agents (its repository's `LICENSE-MIT`); craft-psd, no longer built, removed. The license files of VectorCraft and craft-libs have the same checksums |
| `about.hbs`, `THIRD_PARTY_NOTICES.md` | VectorCraft v0.25.3 and craft-libs `22334cf` with their commits; `skrifa` among craft-libs' patched crates, with its copyright; craft-ai-integrations with its commit; FOGRA51/52, which `craft-cms` now compiles in too. New section "MPL-2.0 components": where the source of acadrust (storytold's fork at `468b9d8`) and option-ext is, and the MIT notice of ACadSharp from acadrust's `THIRD_PARTY_NOTICES.md`. The opening no longer says there is no MPL. The generated part has MPL-2.0 (2), CC0-1.0 and CDLA-Permissive-2.0, and ring, rustls-webpki and untrusted under ISC |
| `docs/design-policy.md`, `docs/architecture.md` | The referenced commit, `skrifa` (chapter 8), the license policy and its exceptions (chapter 9, section 13.2 #4), the new commands (section 4.7), the revisions |

### Commands run and results

| Command | Result |
|---|---|
| `cargo fetch` | 600 → 649 packages (1m 48s) |
| `cargo deny check licenses sources bans`, before `deny.toml` changed | acadrust, option-ext (MPL-2.0), notify (CC0-1.0), webpki-roots (CDLA-Permissive-2.0) rejected; storytold/acadrust and storytold/craft-ai-integrations not allowed as sources. After: ok |
| `cargo build --locked` | Succeeded in 2m 55s, no warnings. After rustls-webpki moved, 1m 24s |
| `cargo test --locked` | All 87 passed (60 unit, 25 E2E, 2 for the PDF backend), `every_allowed_command_exists_in_the_engine` among them; again after rustls-webpki moved |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | No changes |
| `cargo deny check` | bans, licenses and sources ok. advisories failed on serde_json 1.0.151: RUSTSEC-2026-0649 and -0650 (fixed in 1.0.157) and -0659 (fixed in 1.0.156), published after 2026-12-06; serde_json is the same version as before the update, and upstream's v0.25.3 lock has 1.0.154, its `main` 1.0.157. Warnings that serde, serde_core and serde_derive 1.0.229 and pin-project-lite 0.2.17 are yanked (upstream's lock has the same versions) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Not checked

- The running server: the ArtServer running is the build before this update, and Claude didn't start the new one
- From Claude Code, the Windows build (by hand), and the Linux CI (not pushed)
- serde_json's advisories against ArtServer's own use (rmcp and ArtServer parse JSON from the clients); not fixed here, as it isn't part of the update

### Next steps

1. Decide whether to move serde_json to 1.0.157 (`cargo update -p serde_json`), apart from the update
2. The project owner restarts ArtServer from the new build and checks it (a session, a document, text, the exports); the CI after the push
3. Follow #11953; when a release has the fix, update and check that a font given by its Japanese name is stored by its English name and that the `.ai` opens in Illustrator without Missing Fonts
4. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
5. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
6. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well; whether to replace a crate in ArtServer until #11953 is fixed
7. Not answered yet: whether Illustrator opens the text of a v0.25.2 `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line of `font-name-both.ai`
8. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*.ai` and `font-name-ja-missing-fonts.png` while #11953 isn't fixed

## 2026-12-13 serde_json 1.0.157

The update (`08ecdaf`) was pushed, and its Linux CI (run 49089260179, `cargo check`) succeeded in about 5 minutes.

The project owner asked for serde_json to move to 1.0.157, for the three advisories the entry above left: RUSTSEC-2026-0649 (deserializing `RawValue` from a map skips the JSON check), -0650 (parsing a `Value` from untrusted input can get past the nesting limit of 128 and overflow the stack) and -0659 (a `bool` map key can give an error message that isn't UTF-8). rmcp and ArtServer parse the JSON the clients send. The project owner allowed the same commands as for the update.

| Command | Result |
|---|---|
| `cargo update -p serde_json --precise 1.0.157` | serde_json 1.0.151 → 1.0.157; no other version moved. Upstream's `main` has 1.0.157 too |
| `cargo build --locked` | Succeeded in 2m 12s |
| `cargo test --locked` | All 87 passed |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | No changes |
| `cargo deny check` | advisories, bans, licenses and sources ok. Warnings only that serde, serde_core and serde_derive 1.0.229 and pin-project-lite 0.2.17 are yanked (upstream's lock has the same versions) |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded; only serde_json's version changed |

### Next steps

1. The project owner restarts ArtServer from the new build and checks it (a session, a document, text, the exports)
2. Follow #11953; when a release has the fix, update and check that a font given by its Japanese name is stored by its English name and that the `.ai` opens in Illustrator without Missing Fonts
3. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
4. Not done: the Windows build (by hand) since the update; the stress tests of 2026-10-21 again
5. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9; process isolation; whether `list_fonts` returns the names in other languages as well; whether to replace a crate in ArtServer until #11953 is fixed
6. Not answered yet: whether Illustrator opens the text of a v0.25.2 `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line of `font-name-both.ai`
7. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*.ai` and `font-name-ja-missing-fonts.png` while #11953 isn't fixed

## 2026-12-17 Updated to VectorCraft v0.26.0

### Policy

v0.26.0 came out on 2026-12-16 (`8b3e132`, 4,991 commits after v0.25.3; on the `release` branch, not an ancestor of `main`). The project owner asked what to do now, then for the update, on a branch of its own: `update/vectorcraft-0.26.0`, from `main` at `f504137`. The Rust update, the builds and the tests were named in the proposal the project owner agreed to. The defaults of the earlier updates stay: the new commands stay closed, and the allowlist keeps its 626 ids.

### #11953: half of it is in v0.26.0

- #11992 (merged 2026-12-13, `90fb18f`) is in v0.26.0: the `.ai` writer's `font_name` and `font_kept` resolve the stored name with `FontDb::canonical` first (`crates/eps/src/ai_editing/writer/texts.rs:631` and `:697`). A name asked for with a style its family lacks still falls back to `family-style`.
- #11955 (the text commands store the family's own name) is open. On 2026-12-17 the maintainer asked for three changes: a test that panics before its checks, an error when a full face name and another `style` are given, and resolving the family once instead of per run. #11953 stays open.

### What came in

- Rust: `rust-version` is 1.100 (was 1.95), so ArtServer can't build with 1.99.1. `rustup update stable` moved this Mac to 1.100.1 (and rustup to 1.29.3). Rust comes from rustup here now (`~/.cargo/bin`; no Homebrew `rust`), unlike what design policy section 13.1 #2 said.
- Packages: 649 → 652 in `Cargo.lock`, 564 names in the normal build (`cargo tree -e normal --target all`). New: craft-color, craft-color-transform, craft-jsonrpc, craft-psd and ttf-parser. Gone: vectorcraft-geom and vectorcraft-pathops, replaced by craft-geom and craft-pathops. No egui, winit or wgpu. serialport (MPL-2.0), nusb and rusb come only with vectorcraft-cut's `device` feature, which only upstream's desktop app turns on.
- The 16 VectorCraft tools ArtServer publishes: no argument changed. The signatures ArtServer calls are the same.
- `command.batch`: steps gained `fileAccess`, `requireSavePath` and `standalonePaints`. `batch_steps` (`src/policy.rs`) refuses a step with anything but `command` and `params`, so they don't pass.
- `document.open`: new `svgSizing`; the default (`legacy`) reads an SVG at the size it did before.
- Files and the network: nothing that opens ArtServer further was found in the diff (`file_access.rs` gained a check; the language packs and the host's font indexes work only after an app sets them up, which ArtServer doesn't do).
- New commands: 19 (1,116 → 1,135 by the `cmd!` declarations, none removed), listed in design policy section 4.7.

### What changed

| Item | Details |
|---|---|
| `Cargo.toml` | The five VectorCraft revs to v0.26.0, `rust-version` 1.100. `[patch.crates-io]`: craft-libs `a436333` (was `22334cf`) and storytold/egui `2bb73d8` (was `6efc317`), the same crates. The release profile's `codegen-units` is 16, as upstream's is now (was 1) |
| `Cargo.lock` | Resolved by `cargo fetch` from the lock of v0.25.3. url 2.5.8 → 2.5.9 (with form_urlencoded 1.2.3): the engine now uses url itself, and 2.5.8 has RUSTSEC-2026-0592 (a stack overflow in `Url::origin()`); upstream's lock still has 2.5.8 |
| `deny.toml` | RUSTSEC-2026-0192 ignored with its reason: ttf-parser is unmaintained, with no version to move to. Only Create Font uses it (`font_design.rs`, `font_export.rs`), through `document.exportFont` and the five other commands, all closed |
| `about.toml` | `clarify` entries for the four new craft-libs crates; those of vectorcraft-geom and vectorcraft-pathops removed. The license files of VectorCraft and craft-libs have the same checksums |
| `about.hbs`, `THIRD_PARTY_NOTICES.md` | The versions and commits; generated again. No new data compiled in that needs a notice |
| `README.md`, `README.ja.md` | Rust 1.100 or later |
| `docs/design-policy.md`, `docs/architecture.md` | The referenced commit, Rust, the new commands |

`src/` and `tests/` are unchanged.

### Commands run and results

| Command | Result |
|---|---|
| `cargo build --locked` | Succeeded in 4m 20s, no warnings |
| `cargo test --locked` | All 87 passed (60 unit, 25 E2E, 2 for the PDF backend) |
| `cargo clippy --all-targets --locked` | No warnings |
| `cargo fmt --check` | No changes |
| `cargo deny check` | advisories, bans, licenses and sources ok. Warnings only that serde, serde_core and serde_derive 1.0.229 and pin-project-lite 0.2.17 are yanked, as before |
| `cargo about generate about.hbs -o THIRD_PARTY_NOTICES.md` | Succeeded |

### Checked with a running server

The new build ran for a moment on 127.0.0.1:8479 with a token of its own, then was stopped. A session, a document, `add_text`, `draw_shape`, a preview, `list_fonts` with `ヒラギノ角ゴ`, and exports in all five formats worked without an error.

The same text as on 2026-12-06, with the font given in Japanese (`ヒラギノ角ゴ ProN`) and in English:

| | v0.25.2, in Japanese | v0.26.0, in Japanese | v0.26.0, in English |
|---|---|---|---|
| The font in the `.ai`'s editing data | `ヒラギノ角ゴ ProN-W3` | `HiraKakuProN-W3` | `HiraKakuProN-W3` |
| `.ai` export's warnings | `TYPE_ATTRIBUTES` | None | None |
| SVG's `font-family` | `'ヒラギノ角ゴ ProN', sans-serif` | The same | `'Hiragino Kaku Gothic ProN', sans-serif` |

So the `.ai` side of #11953 is fixed in ArtServer, as far as the file shows. The SVG still carries the Japanese name, as #11955 isn't in. The two `.ai` files are `~/Desktop/artserver-output/font-name-ja-v0260.ai` and `font-name-en-v0260.ai`.

### Not checked

- Illustrator with the two files above
- From Claude Code, the Windows build (by hand) and the Linux CI (not pushed)
- The release build with `codegen-units` 16

### Next steps

1. The project owner opens `font-name-ja-v0260.ai` in Illustrator and checks that Missing Fonts doesn't appear; then a comment on #11953 with the result (Claude drafts it, the project owner posts it)
2. The project owner restarts ArtServer from the new build and checks it from Claude Code
3. Merge `update/vectorcraft-0.26.0` into `main`, push, and check the Linux CI
4. Follow #11955; when a release has it, check that a font given by its Japanese name is stored by its English name
5. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
6. Not done: the Windows build (by hand) since v0.16.0; the stress tests of 2026-10-21 again
7. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9 (3.15.0 is out); process isolation; whether `list_fonts` returns the names in other languages as well
8. Not answered yet: whether Illustrator opens the text of the `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line of `font-name-both.ai`
9. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*` while #11953 is open

## 2026-12-17 Illustrator: the font given by its Japanese name is found with v0.26.0

The project owner opened `~/Desktop/artserver-output/font-name-ja-v0260.ai` in Illustrator: nothing came up, so no Missing Fonts dialog (環境にないフォント), which `font-name-ja.ai` of v0.25.2 had shown. The `.ai` side of #11953 is fixed in ArtServer. Whether the text opened as editable type was not asked.

Claude drafted a comment for #11953 with this result and what is left (the SVG's `font-family` keeps the Japanese name, which #11955 covers). The project owner posted it on 2026-12-17 (https://github.com/storytold/vectorcraft/issues/11953#issuecomment-7795448674).

`update/vectorcraft-0.26.0` was merged into `main` (fast-forward, `8fb7ad2`) and pushed. The Linux CI (run 49977842243, `cargo check`) succeeded in about 7 minutes.

### Next steps

1. The project owner restarts ArtServer from the new build and checks it from Claude Code
2. The rest as in the entry above, from its step 4

## 2026-12-17 Checked from Claude Code with VectorCraft v0.26.0

The project owner restarted ArtServer from the new build (the process started at 13:52:52, from `target/debug/artserver` built at 13:34:29) and tried it from Claude Code: it worked. What was called was not recorded.

`/mcp` didn't list `artserver` at first: it was registered (local scope) for `ArtServerWork/ArtServer` and for the old place of the folder, not for `ArtServerWork`, where Claude Code was started. Registered there too with `claude mcp add`, at the project owner's word; Claude Code has to be started again to read it.

### Next steps

1. Follow #11955; when a release has it, check that a font given by its Japanese name is stored by its English name
2. When an alert comes: read it, fix by hand, and check the change to `Cargo.lock`
3. Not done: the Windows build (by hand) since v0.16.0; the stress tests of 2026-10-21 again; the release build with `codegen-units` 16
4. Not decided: which new commands to open (can wait); what `render_preview` does with `traceViews`; whether to follow rmcp past 3.9 (3.15.0 is out); process isolation; whether `list_fonts` returns the names in other languages as well
5. Not answered yet: whether Illustrator opens the text of the `.ai` as editable type, and so whether the descriptions of `export_document` and the README still hold; the Character panel for the English line of `font-name-both.ai`
6. `~/Desktop/artserver-output/issue-4128-check.*` (`.vectorcraft`, `.ai`, `.svg`) and `rmcp39-check.ai` can be deleted on the project owner's word. Keep `font-name-*` while #11953 is open
