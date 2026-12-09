---
title: Android Live Data Usage - Plan
type: feat
date: 2026-11-26
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# Android Live Data Usage - Plan

## Goal Capsule

**Objective:** See the Android phone's current network speed and today's mobile/Wi-Fi usage without opening an app.

**Means:** A native Android app with an explicitly pinned monitoring notification, requesting Live Update / Samsung Now Bar promotion (KTD1–KTD4).

**Authority:** The user selected the phone's own usage over mirroring the Mac or adding a Mac display. Product requirements govern behavior; technical decisions govern implementation within those requirements. Defaults below are proposals, not additional user decisions.

**Execution profile:** One feature, delivered in one PR if implementation is authorized. Prove the notification and measurement path on the target phone early. This request authorizes planning only; implementation, installation, and publication have not begun.

**Stop conditions:** Do not claim Now Bar support until observed on the target phone. If it cannot be promoted, report the cause and the ordinary-notification fallback before declaring the requested experience complete. Do not introduce root access, a VPN, or hidden APIs to work around platform limits.

---

## Product Contract

### Summary

Add an Android app under `android/`, following the currency-exchange app's Pin/Unpin interaction. The proposed first release shows live download/upload speed and today's mobile/Wi-Fi totals in a compact dashboard and monitoring notification.

### Problem Frame

The existing SwiftBar app makes Mac network activity visible at a glance. The user wants that convenience for the phone itself, using the live notification experience already present in the neighboring currency-exchange project.

### Key Decisions

**Measure the Android phone itself.** The user explicitly chose this over displaying Mac usage on the phone or extending the Mac UI. Governs R1.

### Requirements

**Measurement and presentation**

- R1. Measure traffic on the Android device independently of the Mac.
- R2. Display current download and upload rates in byte-based units, with an explicit unavailable state when a fresh measurement cannot be produced.
- R3. Show today's received-plus-sent totals separately for cellular and Wi-Fi, based on the current local calendar day. Cellular includes all SIMs together.
- R4. Distinguish current rate samples from periodically refreshed OS totals. Show when totals were last read; do not present cached values as current or permission failures as zero usage.

**Pinned monitoring**

- R5. Pin starts monitoring from the visible app; Unpin stops the monitoring service and removes its notification. Opening the app alone does not pin it.
- R6. Request Live Update promotion and support Samsung Now Bar where the device permits it. If promotion is unavailable, retain a useful ordinary ongoing notification and show the promotion setting/status in the app.
- R7. Updates are silent. Tapping the notification opens the dashboard. Actual dismissal, when the OS permits it, behaves like Unpin; demotion alone must not create a new notification to defeat the user's choice.
- R8. Daily totals remain queryable after monitoring stops. A reboot or system stop must not fabricate speed, lose OS-recorded daily usage, or resurrect a monitoring session that the user ended.

**Permissions and scope**

- R9. Explain and request notification permission and Usage Access separately. Without Usage Access, offer live speed with totals marked unavailable and a settings link; without notifications, allow foreground dashboard use but do not start a hidden pinned session.
- R10. Keep all measurements local. Use public Android APIs without root, packet interception, an account, or a server.

### Proposed Defaults

These fill gaps in the request and can be revised before implementation:

- Android 16+ baseline, matching the reference app; native Kotlin and platform views.
- Personal installation first, matching the neighboring project. Play Store distribution is a separate decision.
- A first release focused on today's totals and live speeds. Historical charts and per-app breakdowns are follow-up work.
- Resume a pinned session after reboot when Android allows it; otherwise show a tap-to-resume notification. An explicit user stop is always respected.
- Refresh speeds roughly every two seconds while the device is interactive, and less often while the screen is off. Do not hold a wake lock solely for monitoring.

### Notification Content

Lead with `↓ 1.2 MB/s  ↑ 340 KB/s`; show `Today · Mobile 420 MB · Wi-Fi 2.6 GB` underneath. Values are illustrative copy, not measured data.

Use the expanded notification for update time and the Unpin action. Prefer short download-speed text in the status chip if it fits and the device renders it well. The dashboard gives each metric enough space and includes the monitoring state and permission recovery controls. Support light/dark mode, font scaling, and spoken labels for direction arrows.

### Acceptance Examples

- AE1. Covers R2, R5–R7: Pin, start a download, and lock the phone. The notification updates while scheduling is available, remains silent, and opens the dashboard when tapped. Verify Now Bar promotion on the target Samsung device.
- AE2. Covers R3, R8: Unpin, use data, then reopen the app. Today's totals are re-read from Android rather than restarting at zero.
- AE3. Covers R4, R9: Deny or revoke Usage Access. Live speed remains available where supported; totals become unavailable with a recovery link.
- AE4. Covers R7–R8: Unpin while a totals query is finishing, then reboot. No pending result or boot receiver recreates the monitoring notification.

### Scope Boundaries

The Mac plugin and its stored usage remain independent. Existing uncommitted edits to `README.md` and `src/netid.rs` must be preserved.

No cross-device sync, billing estimates, quota alerts, per-SIM accounting, traffic inspection, or classification of connected Wi-Fi hotspots as cellular. Android transport categories govern R3.

Considered and not built: a VPN collector or permanent wake lock to improve coverage. Neither is necessary for the initial public-API design, and both materially change the product's operating cost. Reconsider only with concrete evidence and an explicit request.

#### Deferred to Follow-Up Work

Historical graphs, per-app usage and package-name resolution, billing cycles, widgets, older Android support, and Play Store packaging.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **Independent native Android module.** Create `android/` with package `org.datausage.android`, JDK 17, minimum SDK 36, and compile/target SDK 37, matching the inspected reference configuration. Reuse its Gradle wrapper/toolchain conventions after verifying local build compatibility. Do not port macOS `sysctl`, Network.framework, `nettop`, or the SQLite accounting loop through JNI.
- KTD2. **Separate speeds from totals.** Use `TrafficStats` total RX/TX counter deltas divided by monotonic elapsed time for R2. First samples, negative deltas, unsupported counters, and long sampling gaps establish a new baseline. Do not call total-minus-mobile “Wi-Fi”: other transports and virtual interfaces make that misleading. Validate VPN/tethering behavior on-device and document any observed differences. [TrafficStats](https://developer.android.com/reference/android/net/TrafficStats)
- KTD3. **Android owns daily accounting.** For R3–R4, query `NetworkStatsManager` device summaries separately for mobile and Wi-Fi from local midnight to now, with null subscriber IDs. Run queries off the main thread, initially on dashboard entry, then at most once per minute during active use, and after day/timezone changes. Replace snapshots rather than adding sampled bytes to them. OS accounting can lag; the UI reflects freshness instead of inventing a live adjustment. No persistent usage database is needed for this first release. [NetworkStatsManager](https://developer.android.com/reference/android/app/usage/NetworkStatsManager)
- KTD4. **One service owns the pinned session.** Use a foreground service with the `specialUse` type and a concrete subtype description for user-initiated network monitoring. This is an implementation choice for a personal app, not a claim of Play approval. Do not reuse the exchange app's hourly JobScheduler chain or label passive measurement as `dataSync`. Declare the service permissions and expose the notification promptly when starting. [Foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types#special-use)
- KTD5. **Promotion is an observed capability.** Follow the reference's standard BigText notification for API 36 and evaluate its guarded MetricStyle path for API 37. Use a low-importance channel, one notification ID, an ongoing flag, promotion request, and immutable tap/Unpin intents. Inspect both eligibility and actual promotion; a request is not proof of display. Android's guidance favors user-started, time-sensitive activities with an end, so an indefinitely pinned network monitor is not assured eligibility. Preserve the requested Pin/Unpin behavior and document this limitation rather than disguising it as navigation or progress. [Live Update requirements](https://developer.android.com/develop/ui/views/notifications/live-update), [design guidance](https://developer.android.com/design/ui/mobile/guides/home-screen/live-updates)
- KTD6. **Bound background work and expose freshness.** Start with two-second speed sampling while interactive and fifteen-second best-effort sampling when noninteractive. Coalesce unchanged notification content. Retain sample time in the presentation so a sleeping device does not imply an old rate is current. Reset the speed baseline after a gap exceeding thirty seconds. No exact update cadence is promised during sleep; historical totals remain independent under KTD3. Measure scheduling and energy behavior before adjusting the defaults.
- KTD7. **Persist intent, not counters.** Store pinned intent and minimal settings. The service is the sole collector while pinned; the visible activity uses an activity-scoped collector only while unpinned. Unpin first clears intent and invalidates outstanding callbacks, then stops work and removes the notification. Boot restoration checks intent and permission; a prohibited background start offers tap-to-resume. Reconcile Android's user-stop signal before any restoration, and never use alarms or retry loops to bypass a stop.

### High-Level Technical Design

```mermaid
flowchart TB
  A[Dashboard and Pin action] --> B[Monitoring session owner]
  B --> C[TrafficStats speed sampler]
  B --> D[NetworkStats daily totals reader]
  C --> E[Timestamped usage snapshot]
  D --> E
  E --> A
  E --> F[Single ongoing notification]
  F --> G[Android promotion decision]
  G --> H[Now Bar or ordinary notification]
  I[Unpin or actual dismissal] --> B
```

```mermaid
stateDiagram-v2
  [*] --> Unpinned
  Unpinned --> Monitoring: Pin with notification permission
  Monitoring --> Unpinned: Unpin or actual dismissal
  Monitoring --> Suspended: OS stop or unavailable restart
  Suspended --> Monitoring: Permitted restoration or user resumes
  Suspended --> Unpinned: User stopped or revoked notification permission
```

### Runtime Questions to Resolve During Implementation

- U1 must establish actual Now Bar promotion on the target phone and API availability on its installed Android version.
- U2 must characterize daily total freshness and speed counters with VPN, tethering, transport switches, and sleep. Do not promise carrier-billing equivalence or coverage of forwarded hotspot clients.
- U3 must verify foreground-service restart and user-stop behavior on the target Samsung build. Prefer an honest resume prompt to an unverified auto-start promise.

These require a working app and are verification gates, not reasons to add production code during planning.

---

## Implementation Units

All paths below are proposed additions unless explicitly marked as existing. Kotlin source paths use `android/app/src/main/kotlin/org/datausage/android/`; test paths use the corresponding `src/test` or `src/androidTest` package directories.

### U1. Establish the Android app and notification path

**Goal:** Prove the core notification surface on the target phone before building the dashboard in detail.

**Requirements:** R1, R6, R10. **Dependencies:** None.

**Files:** `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`, `android/gradlew`, wrapper files, `android/.gitignore`, `android/app/build.gradle.kts`, `android/app/src/main/AndroidManifest.xml`, `android/app/src/main/kotlin/org/datausage/android/MainActivity.kt`, `android/app/src/main/kotlin/org/datausage/android/LiveNotification.kt`, resources, and `android/app/src/androidTest/kotlin/org/datausage/android/NotificationCompatibilityTest.kt`.

**Approach:** Apply KTD1 and KTD5, using fixture measurements initially. Follow the neighboring app's notification/channel/settings patterns, with a distinct app identity. Check permission flow and actual promotion on-device early. The instrumentation test checks notification structure and API guards; it cannot prove Samsung's visual promotion.

**Test scenarios:**

1. API 36 builds the standard notification without loading API 37-only classes.
2. API 37 builds its selected supported style with matching labels and units.
3. Promotion disabled retains an ordinary notification and a working settings path.
4. Opening the notification returns to the existing dashboard activity.

**Verification:** App installs alongside the currency app; record device/OS, requested eligibility, actual promotion, and visible surfaces. Remove temporary fixture-only entry points before completion.

### U2. Implement trustworthy measurements

**Goal:** Produce timestamped speed and daily-total snapshots.

**Requirements:** R2–R4, R8–R10. **Dependencies:** U1.

**Files:** `android/app/src/main/kotlin/org/datausage/android/TrafficSampler.kt`, `UsageRepository.kt`, `UsageSnapshot.kt`, `UsageFormatter.kt` in the same directory; `android/app/src/test/kotlin/org/datausage/android/TrafficSamplerTest.kt`, `UsageRepositoryTest.kt`, `UsageFormatterTest.kt`; `android/app/src/androidTest/kotlin/org/datausage/android/UsageAccessTest.kt`.

**Approach:** Apply KTD2–KTD3 with injectable counter and clock inputs. Cache one snapshot in memory; attach each totals result to its requested date/timezone and discard results made obsolete by rollover. Follow `src/units.rs` rounding boundaries where appropriate, retaining explicit byte units on Android.

**Test scenarios:**

1. A 2 MB RX delta over two seconds reports 1 MB/s; a first sample reports pending measurement.
2. Counter reset, unavailable counters, or a long gap resets the baseline without a negative rate or spike.
3. New daily summaries replace old values without adding speed deltas.
4. Midnight, DST, and timezone changes query the correct calendar boundary and reject obsolete results.
5. Denied/revoked Usage Access produces unavailable totals rather than zero; granting it recovers on return from settings.
6. Unit rounding at KB/MB boundaries remains readable and consistent.

**Verification:** Unit tests prove arithmetic/state transitions; instrumentation proves permission/API access. Real-device comparisons establish transport and freshness behavior that mocks cannot validate.

### U3. Own the monitoring lifecycle

**Goal:** Keep the pinned notification updating and stop it reliably.

**Requirements:** R5, R7–R9. **Dependencies:** U1, U2.

**Files:** `android/app/src/main/kotlin/org/datausage/android/MonitoringService.kt`, `MonitoringPreferences.kt`, `UnpinReceiver.kt`, `BootReceiver.kt` in the same directory; update the manifest and notification; `android/app/src/test/kotlin/org/datausage/android/MonitoringSessionTest.kt`; `android/app/src/androidTest/kotlin/org/datausage/android/MonitoringLifecycleTest.kt`.

**Approach:** Apply KTD4, KTD6, and KTD7. Keep sampling and historical queries independently paced. Make Pin/Unpin idempotent and prevent a completed query from reposting after Unpin. Distinguish system demotion from an actual dismissal. Wire permission checks into both visible entry and restoration paths.

**Test scenarios:**

1. Repeated Pin creates one collector and notification; Unpin removes both.
2. Covers AE4: a late query after Unpin cannot repost; reboot preserves the stopped state.
3. Covers AE1: backgrounding and locking the phone retain permitted monitoring without repeated alerts.
4. Process death, system user-stop, reboot, and notification-permission revocation each produce the documented state.
5. Long sleep and wake establish a fresh speed baseline without charging the gap to a single sample.
6. Promotion demotion is respected without cycling notification identities.

**Verification:** Automated lifecycle tests cover races; physical-device checks cover OEM scheduling, user-stop signals, and restoration restrictions. No wake locks, periodic resurrection jobs, or orphan collectors remain.

### U4. Finish the dashboard and delivery checks

**Goal:** Make the measurements understandable and the app straightforward to install and use.

**Requirements:** R1–R10. **Dependencies:** U2, U3.

**Files:** Update `MainActivity.kt`, `android/app/src/main/res/layout/activity_main.xml`, strings/colors/themes/icons; `android/app/src/androidTest/kotlin/org/datausage/android/DashboardTest.kt`; new `android/README.md` and `.github/workflows/android.yml`; carefully extend existing `README.md` without overwriting unrelated edits.

**Approach:** Display the four main metrics, freshness, Pin/Unpin, and actionable permission states. Follow the neighboring app's small native UI and theme structure. Add an isolated Android build/lint/unit-test CI job; preserve the existing macOS Rust checks.

**Test scenarios:**

1. Covers AE2: totals include OS-recorded usage while monitoring was stopped.
2. Covers AE3: denied permissions show clear recovery controls and recover without restarting the app.
3. Activity recreation preserves state without starting a second sampler.
4. Large text, dark mode, and TalkBack retain readable values and meaningful action labels.
5. A fresh installation's setup leads to a usable notification; returning to the dashboard matches its latest snapshot.

**Verification:** Document build/install instructions, required settings, known coverage limitations, and actual device results. Capture before/after battery and scheduling observations under a repeatable idle/transfer workload; do not infer battery life from CPU counters alone.

---

## Verification Contract

During implementation, run Android unit tests, lint, and debug assembly using the new module's Gradle wrapper. Run instrumented compatibility/lifecycle tests on API 36 and 37 where available. These targets are planned; no Android test suite currently exists in this repo.

Physical Samsung validation is mandatory for the requested Now Bar outcome. Cover active transfer, idle, lock screen, prolonged sleep/wake, Wi-Fi/cellular switching, VPN, tethering, permissions revoked, Unpin during an in-flight query, process death, system Stop, and reboot. Compare daily totals with Android settings using matching time windows and accounting delay; document differences without claiming byte-for-byte billing accuracy.

Preserve the existing Rust CI contract: formatting, clippy, tests, and release build. Run those checks if shared files or Rust code change; otherwise the separate Android job is the feature's primary automated gate.

---

## Definition of Done

- U1–U4 satisfy the traced requirements and their verification outcomes.
- The user can pin the phone's usage, see changing speeds and daily totals, and stop the session reliably.
- Now Bar behavior has been observed on the target phone, or its remaining limitation is reported explicitly for the user to decide; an ordinary notification alone is not silently called full success.
- Daily accounting is independent of the sampling session and errors cannot look like zero usage.
- Documentation records permission, sampling, sleep, and transport limitations.
- No temporary fixture screens, abandoned code, cross-device dependency, or changes to unrelated Mac behavior remain.

---

## Sources

Local reference project: `../currency-exchange-widget/README.md`, `android/app/build.gradle.kts`, `android/app/src/main/kotlin/org/exchangerates/android/LiveNotification.kt`, `Refresh.kt`, and `android/app/src/main/AndroidManifest.xml` within that sibling repo. Its hourly scheduling is useful lifecycle context but unsuitable for speed sampling.

Current project: `README.md`, `src/sampler.rs`, `src/units.rs`, and `.github/workflows/ci.yml`. Borrow presentation intent and edge-case discipline; Android uses its own measurement APIs.

Official Android references are linked at the technical decisions they inform. No app was built, installed, or tested during planning.
