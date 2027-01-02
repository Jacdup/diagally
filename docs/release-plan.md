# Diagally release checklist

Pick the first open task whose prerequisites are available on `origin/main`. **Each checkbox is one task with its own branch.** The release target is a public beta. Inspection improvements can follow it.

## How to pick up and finish a task

1. Read [AGENTS.md](../AGENTS.md) and [CLAUDE.md](../CLAUDE.md). Check the task's status, local and remote branches and any existing PR. Coordinate with the current owner before taking over work in progress.
2. Run `git fetch origin`. For a new task run `git switch --no-track -c <branch> origin/main`, using the branch in its heading. Resume an existing task on its own branch. Keep unrelated edits out of the commit.
3. Add `In progress · owner · date` under the checkbox. If blocked, leave it unchecked and record the blocker, evidence and next step. Continue independent work on its own branch.
4. Implement the acceptance criteria below. Add regression tests alongside the change and run the applicable [project checks](build.md#development). Use synthetic fixtures. Keep VINs, raw vehicle logs and proprietary database contents out of Git.
5. When the criteria pass, mark the task `[x]` on its branch. Replace the status note with `Completed · YYYY-MM-DD · owner · checks and results · evidence`. Use a test name, report path or implementation commit. Hardware runs and public downloads require direct verification.
6. Commit the work and checklist update. Fetch and rebase on the latest `origin/main`, preserve other tasks' updates and rerun affected checks. Push the task branch and open a ready-for-review GitHub PR against `main`. Include the task number, changes, checks and limitations. Reuse the same PR for all follow-up work. The owner authorises these task pushes and PRs.
7. **Initial review.** Wait for the separate PR agent to finish. Check the review summary, inline threads and conversation for the submitted revision. Fix the P1 and P2 findings, test the fixes and push them together. If the completed review has no P1 or P2 findings, finish here. Silence alone does not count as a review.
8. **Follow-up review.** After pushing fixes, wait for the agent's one further review of the updated revision. Check both rounds for outstanding P1 and P2 findings. Fix only those, rerun affected checks and push the final changes. Leave P3 and lower priorities for separate work. Stop after this round.
9. Report the PR link, review outcomes, checks and any blockers to the owner. Reopen the checkbox if a blocker prevents completion. Leave merging and public releases to the owner unless separately authorised. The checklist on main records merged work.

## Decisions already made

- **PyRen.** The maintainer has chosen to proceed with the existing implementation and assume continued use of the PyRen-derived code. No rewrite is scheduled. The project review found no PyRen licence statement. Record this as a maintainer assumption, with redistribution permission still unverified. See [credits](build.md#credits-and-licensing).
- **Write Mode.** The owner revised task 2 on 2026-12-31. A successful ordinary read from the control unit on the current connection enables changes in Write Mode. Do not send additional identity requests. Keep confirmations, programming restrictions and the optional backup.
- **Hardware.** The owner confirmed Bluetooth adapter testing and testing on a Suzuki Swift, Suzuki Baleno, Kia Picanto and Mercedes-Benz. The [hardware record](hardware-validation.md#tested-so-far) includes the Duster results. Treat each vehicle and adapter as a separate observation until the pairings and outcomes are known.

## Before the public beta

### 1. Release credits · `release/credits`

- [x] Document the origin and licence of the code and data shipped with the app.

  Completed · 2026-12-30 · Codex · [Release notices](../NOTICE.md) and [package checks](../tools/release-notices.test.mjs). Notice tests and Windows staging checks passed. Linux CI verifies the extracted Debian package. Task 10 covers outstanding distribution checks.

  Check DDT4All, the PyRen references, OBD descriptions, addressing data, translations and bundled assets. Match the README, build notes, source licence and package notices to the findings. Record unresolved terms accurately. Verify that the release files include the notices and identify the corresponding source revision. Keep user-supplied ECU databases out of the packages.

### 2. Require a successful read · `release/verify-ecu`

- [x] Require a successful ordinary read from the same control unit on this connection before making changes.

  Completed · 2026-12-30 · Codex · Revised 2026-12-31 in `release/config-backup` per owner decision. Formatting, Clippy, 426 Rust tests, Svelte check, 85 UI tests and production build passed. See `an_ordinary_read_allows_changes_even_with_ambiguous_or_partial_identities` and `clears_only_confirmed_responders_without_identity_probes`.

  Apply this rule in Diagnostics, ECU Edit, plugins and macros, including Demo. Discovery, saved data and session setup alone do not qualify. Do not require a unique database match, a VIN or an extra identity check. Discard readings when the vehicle, adapter or bus line changes. Preserve the [ECU](../app/src-tauri/src/diagnostics.rs) and [OBD](../crates/diag/src/session/connection.rs) fault clear confirmations, including their five-minute expiry and exact target lists.

### 3. Save original configuration · `release/config-backup`

- [x] Offer a local backup of the original settings before applying a configuration change.

  Completed · 2026-12-30 · Codex · Formatting, Clippy, workspace tests, Svelte check, 85 UI tests and production build passed. See `backup_uses_the_simulated_ecu_even_when_the_display_is_stale` and [backup failure tests](../crates/diag/src/session/tests/backups.rs). Synthetic tests only. No automatic restore.

  Build on task 2. Read the original values from the selected ECU before sending a change. Save the ECU identity, time, relevant setting names and original values in a file the user can inspect. Identify any settings that could not be read. If the user requests a backup and cancels it or saving fails, stop before writing and offer a retry.

  Verify the saved values against a simulated ECU, including a case where the displayed value is stale. Test cancellation, read failure, save failure and a change of connection. The owner removed background identity checks during saving on 2026-12-31. Automatic restoration is outside this task.

### 4. Vehicle overview at startup · `release/vehicle-overview`

- [x] Open Overview first on every main-window launch, including a fresh install.

  Completed · 2026-12-30 · Codex · Formatting, Clippy, workspace tests, Svelte check, 85 UI tests and production build passed. See [Overview tests](../app/src/overview.test.ts) and `choosing_a_definition_after_changing_projects_cannot_restore_old_units`. A headless browser with synthetic replies verified startup, Demo, complete, partial and failed checks, live data navigation, report export, reconnection and project selection. No hardware run.

  Put Connect and Demo on the disconnected overview. After connection, show vehicle identity when known, adapter status, battery voltage when available, identified and unidentified units, fault counts, readiness and last scan time. Provide direct actions to scan, view faults, open live data and save a report.

  Distinguish unscanned, incomplete, failed and successful checks. A missing reply must never appear as a zero fault count. Test first launch, Demo, partial results, disconnect and switching cars. Clear stale readings. Start with [screen registration](../app/src/screens.ts) and [the main window](../app/src/App.svelte).

### 5. Vehicle identification and profiles · `release/vehicle-profiles`

- [x] Identify the vehicle where possible and apply the user's confirmed profile.

  Completed · 2026-12-31 · Codex · Formatting, Clippy, 415 Rust tests, Svelte check, 93 UI tests, three notice tests and production build passed. See [profile tests](../app/src/vehicleProfiles.test.ts) and [identification limits](vehicle-profiles.md). Headless browser checks covered correction, project suggestions, conflicts, reconnection, dashboard recall and changing cars during live readings. Synthetic replies only.

  Use standard identification reads first. Suggest a make, model and compatible live readings where supported. Offer manual selection and correction. Remember confirmed choices, and suggest a matching project when the user supplies an ECU database. Show the selected vehicle on Overview once task 4 lands.

  Test returning cars, missing or conflicting VINs, different cars on the same adapter and a user correction. Keep uncertain identities separate. A guessed profile cannot authorise writes.

### 6. Scan history and comparison · `release/scan-history`

- [x] Save dated scans locally and compare two scans of the same car.

  Completed · 2026-12-31 · Codex · Formatting, Clippy, 431 Rust tests, Svelte check, 108 UI tests, three notice tests and production build passed. See [comparison tests](../app/src/scanHistory.test.ts), [controller and truncated reply tests](../crates/diag/src/session/tests.rs) and [user guide](user-guide.md#compare-scans). Headless Chrome verified a simulated repair, partial rescan, incomplete fault previews and reports, conflicting VINs, two cars on one adapter, separate Demo history and offline comparisons after restart. Synthetic replies only.

  Reuse the identity handling from task 5. Record which units replied, coverage, codes and reported statuses. Show new, recurring and resolved faults, missing units and readiness changes. Keep a previously reported fault indeterminate when the follow-up check failed or omitted that unit.

  Verify comparison before and after a simulated repair, a partial rescan, two cars sharing an adapter and a restart. Keep Demo sessions separate from real histories.

### 7. Hardware validation · `release/hardware-validation`

- [ ] Publish a compatibility table backed by individual test results.

  Blocked · 2026-12-31 · Codex · [Partial compatibility table](hardware-validation.md#tested-so-far). Only Bluetooth serial ports were present. No Duster and Renolink USB pair was available for a live retest. The scripted filter failure test passed. Follow the [Duster retest](hardware-validation.md#duster-retest) and record recovery, timed scans, refreshes, missed replies and a same-equipment comparison with a compatible reference tool.

  Follow the [hardware checklist](hardware-validation.md). Record vehicle model and year when known, adapter and transport, app version, operating system, checks run, results and limitations. Start with the owner-confirmed tests above. Retest the Duster's missed ABS reply with the Renolink cable and check recovery after a disconnect.

  Compare ECU discovery, faults and selected live values against a reference tool on the same equipment. Record scan duration, refresh timing and missed replies. Label unverified combinations explicitly. Update the README to agree with the table. Record partial results if hardware is unavailable.

### 8. Interface polish · `release/ui-polish`

- [x] Make the main workflows usable on narrow and desktop windows in both themes.

  Completed · 2027-01-01 · Codex · [PR #27](https://github.com/Jacdup/diagally/pull/27). Per owner feedback, Overview now opens faults from the result card and leaves live readings in Dashboards. The two shortcut buttons from task 4 were removed.

  Round one addressed three P2 findings. Synthetic tests covered write attempts with lost replies, specific missing fault checks in HTML and print, and read-only recovery of unlinked VIN and shared Demo histories from IndexedDB. See `report_invalidation_follows_attempted_writes_even_when_the_reply_is_lost` and the [profile tests](../app/src/vehicleProfiles.test.ts).

  Overview, diagnostics, comparisons and reports omit generic partial-scan notices. Scan history follows the selected car. Headless Chrome verified partial results, switching between two cars of the same model, forgetting the selection and reopening each history offline after a restart.

  The app header uses the compact Diagally wordmark above the navigation rail. HTML and PDF reports keep the full logo and show the Git tag and build number below the title, for example `v1.0.0-58`. Both export buttons reuse scans for five minutes. [Report tests](../app/src/diagnosticReport.test.ts) cover expiry, missing replies, refreshed readings and inventory changes. Headless Chrome verified the exported version and counted vehicle reads across exports, a car switch and a reconnect.

  Round two addressed one P2 finding. Writes retire fault clear permissions and refresh open fault panels. See `a_separate_write_retires_clear_permits_until_another_complete_read`. Headless Chrome verified a write during confirmation, a truncated recheck and the outcome of the initiating clear.

  Formatting, Clippy, 434 Rust tests, Svelte check, 123 UI tests, three notice tests and production build passed. Headless Chrome covered connection errors, scanning, cancellation, faults, live readings, recording, two cars’ history tables, settings, offline HTML, PDF generation, keyboard controls and scaling at 360 × 520 and 1100 × 760 in both themes. Synthetic replies only. See the [guide and screenshots](user-guide.md), [trip tests](../app/src/trips.test.ts), [contrast tests](../app/src/presentation.test.ts) and `cancelling_discovery_discards_partial_results_and_allows_a_fresh_scan`.

  Check the shared toolbar spacing, including existing `.grow` elements, and keep navigation and primary actions visible. Make scan progress, cancellation, connection errors and recovery steps clear. Explain when a database is required. Distinguish missing readings from valid zeroes and make Demo visible on simulated reports.

  Check keyboard navigation, scaling, contrast, a 360-pixel window and the default desktop size. Walk through connection, scanning, viewing faults, live data, recording and report export. Update the [user guide](user-guide.md) and screenshots to match.

### 9. Private sharing · `release/private-exports`

- [ ] Let users share a report or support logs with vehicle identifiers removed.

  Offer a redacted copy while preserving the user's local originals. Check HTML, printed PDF, filenames, conflicting VINs and diagnostic logs, including encoded identifiers. Test with synthetic identifiers and verify that the exported copy contains none of them. Document what is stored locally and how to share it.

### 10. Downloadable builds · `release/downloads`

- [ ] Prepare versioned Windows and Ubuntu downloads and verify the public release.

  Extend the [Windows](../.github/workflows/windows.yml) and [Linux](../.github/workflows/linux.yml) workflows. Produce a portable Windows ZIP and Ubuntu 24.04 x64 package from one tag. Align the app version, About screen and release notes. Include checksums, source, notices, known limitations, supported hardware and a feedback link.

  Before publication, record the distribution review for the release tag. Check the bundled dependencies and include their required notices. Verify the replacement icon in both packages and update its credit. Document the basis for redistributing the PyRen-derived code and the underlying address data. The development assumption alone leaves those terms unresolved. Keep the release in draft while any of these checks remain open.

  Install on clean systems and complete Demo → Scan → Export. Record the tested build and results for each platform. Confirm that both packages’ `SOURCE.txt` links point to the commit behind the release tag. Verify signed-out access to the complete corresponding source at those links, including build scripts. After the owner authorises publication, verify both downloads while signed out, check their hashes and link them from the README. If only a draft exists, record the draft and leave this task open.

## After release

### 11. Used-car inspection reports · `followup/inspection-reports`

- [ ] Improve the existing [used-car inspection](systems.md) with a printable first-page summary.

  Show coverage, mileage comparisons, fault-clearing indicators, VIN discrepancies, engine history and available crash records. Distinguish measured values, estimates, unavailable checks and conflicting evidence. Keep the detailed results accessible. Verify the screen, HTML and PDF with complete, partial and contradictory synthetic examples. This task can ship after the public beta.
