# Data Usage for Android

A standalone Android 16+ companion to the SwiftBar project. It measures the **phone's** traffic: download/upload speed and today's combined received/sent totals for mobile data and Wi-Fi. It does not need a Mac connection.

## Use

1. Open **Data Usage**. Live speed begins while the dashboard is visible.
2. Select **Allow Usage Access**, enable it in Android Settings, and return. This separately unlocks daily mobile/Wi-Fi totals.
3. Tap **Pin** and allow notifications. Monitoring continues in a silent foreground notification until **Unpin**. Tap the notification to reopen the dashboard.
4. If needed, use the promotion settings button to allow live notifications. The dashboard reports actual promotion; Android and Samsung decide where it appears. Ordinary ongoing notifications remain usable when promotion is unavailable.

Opening the app alone never pins it. Unpin, notification dismissal (when Android permits dismissal), or Android's active-apps **Stop** ends the session. A previously pinned session attempts to resume after boot; a blocked background start offers a tap-to-resume notification. No alarms or retry jobs bypass an explicit stop.

## Measurements and battery behavior

- Speed uses public `TrafficStats` RX/TX counter deltas and monotonic elapsed time. It combines available device interfaces; it is not a per-transport speed meter. Unsupported counters, resets, and gaps over 30 seconds establish a new baseline.
- The status-bar pill shows today's mobile-data total (download + upload), including while the screen is off. Without a valid current-day total it falls back to the notification icon. It never substitutes a speed, yesterday's usage, or a fabricated zero. Totals can lag Android's accounting.
- The dashboard and notification retain reported download/upload rates. The dashboard explains that hotspot speeds may be delayed. An unchanged counter is not proof of inactivity: Android's offload accounting can return stale hotspot statistics, then catch up in batches. No `Idle` label or smoothed speed is shown in the pill.
- Daily totals come from `NetworkStatsManager`, queried off the UI thread from local midnight to now. Mobile includes all SIMs. New results replace old snapshots; live bytes are never added to Android's totals.
- Totals refresh on dashboard entry and at most once per minute during continuous monitoring. Android accounting can lag. Sample time and totals-read time are displayed in the dashboard; the notification keeps only speeds and today's totals. Permission failures are unavailable values, never fabricated zero usage.
- Sampling is approximately every two seconds while interactive and every fifteen seconds otherwise. There is no wake lock. Android can delay work during sleep; noninteractive notifications label speeds as the last sample. No exact background cadence or battery-life claim is made.
- VPNs, tethering, virtual interfaces, and OEM accounting can affect coverage. Hotspot Wi-Fi remains Wi-Fi. Forwarded hotspot-client traffic and carrier-billing equivalence are not promised.
- Measurements stay on-device: no Internet permission, account, telemetry, VPN, root, or usage database. Pinned intent is excluded from backup/restore.

The standard `BigTextStyle` is used on API 36 and later so speeds and both totals remain visible together. API 37's optional metric style is not needed for the first release.

## Build and install

Requires JDK 17 and Android SDK platform 37.0/build tools 36.0.0. Point `ANDROID_HOME` at the SDK, or put `sdk.dir=/path/to/sdk` in ignored `local.properties`.

```sh
cd android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug :app:assembleDebugAndroidTest
adb install --user 0 -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start --user 0 -n org.datausage.android/.MainActivity
```

Use `--user 0` for installs and device commands so Samsung's Dual App profile does not receive a duplicate installation. The debug build is suitable for this personal installation. Keep its signing key for future updates; release signing and store distribution are not configured.

To run device tests on a dedicated authorized Android 16+ device, allow notification permission first. Tests exercise Pin/Unpin and leave monitoring off. Run once with Usage Access denied and once granted to cover both paths:

```sh
adb install --user 0 -r app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb shell pm grant --user 0 org.datausage.android android.permission.POST_NOTIFICATIONS
adb shell am instrument --user 0 -w org.datausage.android.test/android.test.InstrumentationTestRunner
```

## Verification

Tested on a Samsung Galaxy S23 FE (SM-S711U1), Android 16 / API 36, on 2026-11-26. Observed actual promoted notification flags and Samsung Now Bar content, real speed updates, OS daily totals, denied/granted Usage Access, repeated Pin, Unpin without reposting, and Android Stop followed by reopening without resuming. The dashboard and lock-screen notification were inspected on the device. Unit tests cover rate arithmetic, resets/gaps, day/timezone boundaries, replacement accounting, and formatting.

API 37 runtime, a full reboot, extended Doze, VPN/tethering attribution, transport switching, TalkBack, and controlled battery measurements remain unverified. These limits apply to automatic restoration and accounting coverage; the observed live notification works on the tested phone. The automated stopped-boot check invokes the receiver with pinned intent cleared; it is not a real reboot test.

The five device tests passed with Usage Access denied and granted. One granted-access run intermittently failed the persisted Unpin-state assertion; its isolated rerun and two subsequent complete runs passed. The cause is unresolved, so further lifecycle testing is still warranted.

The daily-total pill update passed six unit tests, lint/build, and six device tests with Usage Access granted. Notification checks cover the mobile total, missing/revoked access, failed reads, midnight rollover, a real zero, and paused monitoring.

A passive hotspot investigation on the same phone found live BPF forwarding counters advancing while the cached provider counters remained unchanged. A temporary probe running with the app's permissions could not read `/proc/net/dev` or the cellular interface's `/sys/class/net/.../statistics/{rx,tx}_bytes` files (`EACCES`). Public mobile and per-interface RX APIs returned matching readings; no fresher supported source was established. The probe was removed. No speed tests, generated downloads, root access, or networking-setting changes were used. See Android's [cached offload accounting implementation](https://android.googlesource.com/platform/packages/modules/Connectivity/+/75cd08977dce9f5a9bb24846743860e1ed8f0b01/service-t/src/com/android/server/net/NetworkStatsService.java#2239).

Android CI builds both APKs and runs unit tests/lint independently of the existing macOS checks.
