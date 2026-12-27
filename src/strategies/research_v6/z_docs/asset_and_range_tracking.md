# Research V6 asset scanning and range tracking

V6 tracks **asset eligibility** and **range validity** separately. The asset scan finds symbols that can start tracking a range. The range refresh finds or updates one support/resistance pair per symbol. A range can stay active after the symbol loses eligibility, and an eligible symbol can have no range at all.

## Lifecycle at a glance

### Asset eligibility

1. **Observe the symbol.** A completed candle adds it to `observed_symbols`, the universe checked by the asset scan.
2. **Qualify the symbol.** Each scheduled scan checks candle freshness and the enabled USD volume, RVOL, and 24-hour price-move filters. A passing symbol enters `eligible_symbols` immediately.
3. **Apply the failure grace period.** With the default of two consecutive failures, the first failed scan keeps the symbol eligible and the second removes it. A passing scan clears its failure streak.
4. **Allow requalification.** A later passing scan puts the symbol back in the eligible set.

### Range tracking

1. **Find a valid pair.** Apply enabled level filters to support and resistance, reject pairs below the minimum width, and rank the remaining pairs by combined strength and relative volume.
2. **Save the winner.** Store one range per symbol with its selected boundaries, full `PriceLevels` snapshot, and validation timestamp. The expiry clock starts at that timestamp.
3. **Refresh or replace.** A fresh qualifying result restarts expiry. Log `REFRESHED` when the boundary prices stay the same or `REPLACED` when they change.
4. **Keep the last valid range after a skip.** Missing or repeated data, a stale snapshot, or no qualifying pair leaves the saved range and expiry unchanged.
5. **Expire the range.** Each one-minute candle checks whether expiry has been reached, including between scheduled refreshes. Remove the range at expiry.

### How eligibility and ranges work together

1. **Eligibility starts tracking.** When both schedules share a boundary, the asset scan runs first. A newly eligible symbol can get its first range on that same boundary if a pair qualifies.
2. **An active range can outlast eligibility.** Each refresh checks eligible symbols and symbols with unexpired ranges. A fresh qualifying result can extend a tracked range even after its symbol leaves `eligible_symbols`.
3. **Expiry ends tracking for an ineligible symbol.** Once its range expires, it needs to qualify in the asset scan again before it can get a new range. A symbol that is still eligible can get a new range at a later qualifying refresh.
4. **Trade entry comes later.** The proposed V1 entry rules use an unexpired range plus the entry checks. A future optional mode can also require current asset eligibility.

## Full lifecycle of one symbol

This example follows a single symbol from discovery to expiry. It uses the normal settings of a **five-minute asset scan**, a **five-minute range refresh**, a **two-failure eligibility grace period**, and a **30-minute range expiry**. Times in the table are event times. A candle after a scheduled boundary triggers work for that boundary, so the output for 10:00 may appear when the 10:01 candle arrives.

| Event time   | Asset eligibility                                                                                | Range action                                                                                                                                                                    | Saved expiry                 |
| ------------ | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------- |
| Before 10:00 | A completed candle adds the symbol to `observed_symbols`. It hasn't qualified yet.               | No range is tracked.                                                                                                                                                            | —                            |
| 10:00        | The symbol passes the asset scan and enters `eligible_symbols`.                                  | The range refresh runs after the scan. A fresh snapshot contains a qualifying pair at **$100–$102**. Save that pair and **every detected level**. Log `RANGE ADDED`.            | **10:30**                    |
| 10:05        | The symbol fails the RVOL check for the first time. It remains eligible during the grace period. | A new detector candle yields the same qualifying pair. Save the new snapshot and reset expiry. Log `RANGE REFRESHED`.                                                           | **10:35**                    |
| 10:10        | The symbol fails the RVOL check again and leaves `eligible_symbols`.                             | Its range is still active, so the symbol remains a refresh candidate. No new pair qualifies. Keep the $100–$102 range, saved snapshot, and expiry. Log `RANGE REFRESH SKIPPED`. | **10:35**                    |
| 10:15        | The symbol is still ineligible.                                                                  | A fresh snapshot yields a new qualifying pair at **$101–$103**. Replace the range and save the full new snapshot. Log `RANGE REPLACED`.                                         | **10:45**                    |
| 10:20–10:40  | The symbol remains ineligible.                                                                   | Refreshes produce no qualifying update. Keep the last saved range and expiry.                                                                                                   | **10:45**                    |
| 10:45        | The symbol remains ineligible.                                                                   | The one-minute expiry check removes the range. Log `RANGE EXPIRED`. The symbol has no active range and leaves the refresh candidate list.                                       | —                            |
| 10:50        | The symbol passes a later asset scan and becomes eligible again.                                 | It can start a new tracked range if the detector produces a qualifying pair.                                                                                                    | Set only if a range is saved |

### How to read the lifecycle

- **Eligibility changes on asset scans.** Passing adds a symbol immediately. Consecutive failures remove it after the configured grace period. This changes `eligible_symbols`.
- **A range changes on a qualifying refresh.** The runner checks eligible symbols and symbols with unexpired tracked ranges. A qualifying result adds, refreshes, or replaces an entry in `tracked_ranges`.
- **A skipped refresh leaves the saved entry intact.** Missing source data, a missing or stale snapshot, a previously used source candle, or no qualifying pair leaves the boundaries, full snapshot, and expiry unchanged.
- **Expiry is checked every minute.** A range saved at 10:00 with a seven-minute test expiry is removed at 10:07, even when the next range refresh is scheduled for 10:10. An expired symbol still in `eligible_symbols` can form a new range on a later successful refresh.
- **Trade entry will consume the active range.** In the proposed V1 entry logic, the symbol in this example could still be considered for entry from 10:10 until expiry if the current price and other entry rules allow it. The engine will handle accepted orders and open positions. Keeping an entry-time range on the trade is deferred.

### What the saved snapshot contains

A successful refresh stores the selected support and resistance with the **full `PriceLevels` snapshot from the same refresh**. For example, if the detector returns five levels and the selector uses two as boundaries, the snapshot still contains all five. Later, entry logic can look up the currently tracked range and read `range.snapshot.levels` for the complete list.

## Configuration

These are the V1 settings discussed and used in the backtest. Live and backtest each own their configuration and runtime state.

| Setting                                |                  V1 value | Purpose                                                                       |
| -------------------------------------- | ------------------------: | ----------------------------------------------------------------------------- |
| `asset_scan_interval_secs`             |                  `5 * 60` | Schedule an asset scan every five minutes.                                    |
| `min_volume_usd`                       |       `Some(1_000_000.0)` | Require at least $1 million in rolling 24-hour USD volume.                    |
| `rvol_timeframe`                       | `Timeframe::FIVE_MINUTES` | Candle duration for the asset scanner's relative volume.                      |
| `rvol_period`                          |                      `20` | Number of prior candles in the RVOL baseline.                                 |
| `min_rvol`                             |               `Some(1.5)` | Require asset RVOL of at least 1.5×.                                          |
| `min_24h_move_pct`, `max_24h_move_pct` |                    `None` | Optional minimum and maximum absolute 24-hour price move.                     |
| `asset_scan_failures_before_removal`   |                       `2` | Remove a previously eligible symbol on its second consecutive failed scan.    |
| `PriceLevelConfig.timeframe`           | `Timeframe::FIVE_MINUTES` | Detector candle duration. Read it through `price_level_detector.timeframe()`. |
| `PriceLevelConfig.lookback_secs`       |             `6 * 60 * 60` | Detector lookback of six hours.                                               |
| `min_price_level_strength`             |                    `None` | Optional minimum raw strength for each range boundary.                        |
| `min_price_level_relative_volume`      |                    `None` | Optional minimum relative volume at each range boundary.                      |
| `min_price_level_touches`              |                    `None` | Optional minimum number of touches for each range boundary.                   |
| `min_range_width_pct`                  |                     `1.0` | Require at least 1% between the support and resistance prices.                |
| `range_refresh_interval_secs`          |                  `5 * 60` | Schedule attempts to find or update ranges every five minutes.                |
| `range_expiry_secs`                    |                 `30 * 60` | Expire a range 30 minutes after its last qualifying refresh.                  |

For optional filters, `Some(value)` applies the threshold and `None` disables that threshold. Asset RVOL measures activity in the latest usable candle. A price level's `relative_volume` describes activity around reactions to that level. The two values serve different decisions.

## Event-time scheduling

1. `BarClosed` uses the candle's end timestamp in milliseconds.
2. A one-minute candle checks the pending asset scan and range refresh schedules. Each runner uses its own configured interval. A zero interval disables that schedule.
3. A boundary becomes due when a later one-minute candle arrives. For example, the 10:06 close can trigger the 10:05 boundary. The scheduled time is the analysis cutoff.
4. When both jobs are due, process the earlier pending boundary first. On a tie, run the asset scan first so the range refresh uses the updated eligible set.
5. After the scheduled work, check expiry against the current one-minute candle close. Then add the symbol to the observed universe and store the incoming candle. Store completed candles from every timeframe.

Use whole-minute refresh intervals with this clock. The detector timeframe is independent of the refresh interval. A one-minute range refresh paired with a five-minute detector will often see the same source candle on consecutive checks.

The runners rely on candle events advancing event time. The comparison is strictly later than the pending boundary, so a final replay boundary can remain pending unless a later event arrives or replay explicitly flushes it. If event timestamps jump over several intervals, the current runners process the pending boundary and resume at the next aligned boundary rather than replaying every missed interval.

## Asset scan

`scan_eligible_assets` evaluates `observed_symbols`, the set of symbols seen in completed candle events. It uses candles ending at or before the scheduled scan timestamp.

### Evaluation order

1. **One-minute candle freshness.** The latest usable one-minute candle must be no more than **three minutes old**. This check applies to every candidate. Its close timestamp anchors the 24-hour indicator windows.
2. **24-hour USD volume.** When enabled, call `volume_usd` with the 1,440-minute lookback. Reject an unavailable or non-finite result or a total below the configured minimum.
3. **Asset RVOL.** When enabled, use candles from the configured RVOL timeframe. The latest RVOL candle can be up to one configured bar old, or five minutes with the V1 settings. Call `relative_volume` with the configured period. A period of 20 uses 20 prior candles as the baseline. Gaps can make those candles span more than 100 minutes.
4. **Absolute 24-hour price move.** When either bound is enabled, call `price_pct_change` and compare its absolute value with the enabled minimum and maximum. A move of −4% and a move of +4% both count as 4%.

The scanner delegates history sufficiency to the indicators. It uses candle freshness to reject stale data and does not require perfectly consecutive bars itself. A calculation that returns no finite value produces the corresponding `Unavailable*` rejection.

### Eligibility and the grace period

- A passing symbol joins `eligible_symbols` immediately and clears any failure streak.
- A previously eligible symbol remains eligible until it reaches the configured number of consecutive failed scans. With `2`, the first failure keeps it eligible and the second removes it. A pass in between resets the streak.
- `0` and `1` both remove on the first failure. A symbol that leaves the scanned candidate universe is removed immediately.
- The scanner returns the first rejection reason per symbol. The runner applies the grace period separately, so a symbol can fail the current scan and still be eligible.

In the scan summary, `failed_this_scan` counts raw scan failures. `eligible` and `symbols` show the effective set after the grace period.

## Range selection

Range selection uses the detector's `PriceLevels` snapshot. The detector supplies each level's representative price, zone bounds, type, strength, relative volume, touches, and other reaction metrics.

1. Filter individual levels against the enabled minimum strength, relative volume, and touches. **Both** selected boundaries must pass.
2. Form support/resistance pairs with the resistance price strictly above the support price. A `SupportResistance` level can serve on either side of a pair.
3. Compute width using representative prices, with support as the denominator. Discard pairs below the minimum width.
4. Score the qualifying pairs. Each boundary uses raw strength and raw relative volume. Select the pair with the highest combined score. Use wider width to break equal scores.

```text
width_pct   = (resistance_price - support_price) / support_price × 100
level_score = strength + 5 × relative_volume
range_score = support_score + resistance_score
```

The representative level price can differ slightly from the midpoint of its zone. The selector uses the representative price for width. Current market price is evaluated later at trade entry, where V6 can decide whether an entry slightly outside the range is allowed.

### Example from the VVV selector fixture

The $32.9287 support scores **73.74**, from strength **57.44** and relative volume **3.26×**.

| Resistance | Strength | Relative volume | Range width | Combined score |
| ---------- | -------: | --------------: | ----------: | -------------: |
| $33.52     |    90.00 |           4.00× |       1.80% |         183.74 |
| $33.70     |    66.00 |           1.00× |       2.34% |         144.74 |
| $34.00     |    60.00 |           3.00× |       3.25% |         148.74 |

At a **0.05% minimum**, the $33.52 resistance qualifies and wins. At **2.00%**, width rules out the $33.52 pair and the $34.00 resistance wins among the qualifying pairs. The detector snapshot retains the full level list regardless of the selected pair.

## Range refresh and expiry

At each due refresh, remove expired ranges as of the scheduled boundary and build the candidate list from **currently eligible symbols** plus **symbols with unexpired tracked ranges**. Evaluate each symbol once.

A qualifying save stores an owned `TrackedRange` in `tracked_ranges`, keyed by symbol. It contains:

- Selected support and resistance, including their zone bounds and reaction metrics.
- Range width and combined score.
- The **full `PriceLevels` snapshot** from that qualifying refresh, including levels that were not selected.
- `last_validated_at_ms`, the scheduled timestamp of the successful refresh.
- `last_source_candle_end_ms`, the latest detector candle close used for that save.

| Refresh outcome                                               | Result                                                                                           |
| ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Fresh snapshot, newer source candle, and qualifying pair      | Save the pair and full snapshot. Reset expiry even if both boundary prices stay the same.        |
| Missing source candle or snapshot                             | Keep the existing range and expiry, if present.                                                  |
| Source candle already used for the saved range                | Keep the existing range and expiry.                                                              |
| Snapshot's `calculated_ts` differs from the scheduled refresh | Keep the existing range and expiry.                                                              |
| No pair qualifies                                             | Keep the existing range and expiry.                                                              |
| Range reaches expiry                                          | Remove it. A symbol that is still eligible can create a new range on a later qualifying refresh. |

Expiry is `last_validated_at_ms + range_expiry_secs * 1_000`. The one-minute expiry check runs after the due jobs, so expiry can happen between range refreshes. The refresh runner also checks expiry at its own scheduled boundary.

A symbol that loses asset eligibility can still refresh its unexpired range. A successful refresh can extend its lifetime while it is ineligible. Once the range expires, the symbol drops out of the refresh candidates unless it is eligible again.

## Logs and file map

State updates run regardless of `debug_mode`. Debug output shows the scan, refresh candidates, and range lifecycle. The price-level summary and detailed logs are useful for inspecting detector output, but the stored range is the result of selection.

| Log                     | What it tells you                                                                       |
| ----------------------- | --------------------------------------------------------------------------------------- |
| `ASSET SCAN`            | Scheduled timestamp, observed candidates, effective eligible symbols, and raw failures. |
| `PRICE LEVELS`          | Detector snapshot details or counts for the symbol being logged.                        |
| `RANGE REFRESH`         | Scheduled refresh timestamp and candidate symbols.                                      |
| `RANGE ADDED`           | First qualifying save for a currently untracked symbol.                                 |
| `RANGE REFRESHED`       | Fresh qualifying save with the same representative boundary prices.                     |
| `RANGE REPLACED`        | Fresh qualifying save with a changed support or resistance price.                       |
| `RANGE EXPIRED`         | Removal at the logged event-time expiry check.                                          |
| `RANGE REFRESH SKIPPED` | Reason and retained boundaries and expiry for a symbol that already has a saved range.  |

The save logs include the strategy name, symbol, scheduled timestamp, boundary prices, and `expires_at_ms`. Skip reasons include `missing_source_candle`, `missing_snapshot`, `repeated_candle`, `stale_snapshot`, and `no_qualifying_pair`. A cached snapshot may produce `repeated_candle` first when the source candle has not advanced.

| Path within V6                                                                 | Responsibility                                                                                                   |
| ------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------- |
| `state.rs`, `backtest_state.rs`                                                | Configuration, observed and eligible symbols, failure streaks, detector, tracked ranges, and pending timestamps. |
| `strategy.rs`, `backtest_strategy.rs`                                          | Constructor settings, candle handling, runner order, and expiry between refreshes.                               |
| `shared_logic/asset_scan.rs`                                                   | Eligibility indicators, freshness checks, rejections, and consecutive-failure handling.                          |
| `shared_logic/range_selection.rs`                                              | Level filters, width checks, and pair ranking.                                                                   |
| `shared_logic/range_tracking.rs`                                               | Refresh scheduling, candidate collection, snapshot storage, expiry, and lifecycle logging.                       |
| `live_logic/asset_scan_runner.rs`, `backtest_logic/asset_scan_runner.rs`       | Run the asset scan and apply the eligibility result.                                                             |
| `live_logic/range_refresh_runner.rs`, `backtest_logic/range_refresh_runner.rs` | Run detection and shared range lifecycle logic for each due refresh.                                             |
| `shared_logic/tests/range_selection.rs`                                        | Selector examples using a shared fixture.                                                                        |

The reusable detector and price-level logging helpers live under `toolbox/price_levels/`.

## Backtest verification

| Check                                                   | Evidence                                                                                                                                                        |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Asset scan runs before range refresh on a tied boundary | Matching timestamps appeared in the expected order in replay.                                                                                                   |
| Eligibility and tracking are independent                | AAVE was absent from the eligible list and still logged `RANGE REFRESHED`.                                                                                      |
| Same boundaries can get a new expiry                    | 2Z was added, then refreshed with the same prices and an expiry five minutes later.                                                                             |
| Skipped refreshes preserve boundaries and expiry        | Test 1 showed `repeated_candle` and `no_qualifying_pair` with retained values.                                                                                  |
| Expiry happens between refreshes                        | Test 2 showed VVV, LIT, MEGA, and ZEC expire at their logged expiry timestamps, seven minutes after saving and three minutes before the next scheduled refresh. |

**Test 1:** Set range refresh to **1 minute** and expiry to **30 minutes**. Keep the detector at five minutes. Compare a symbol's skip log with its last save.

**Test 2:** Set range refresh to **10 minutes** and expiry to **7 minutes**. Match each `RANGE EXPIRED` event's `as_of_ms` with its last saved `expires_at_ms`. Restore the normal **five-minute refresh and 30-minute expiry** after testing.

The supplied replay did not exercise `missing_snapshot` or `stale_snapshot` for a tracked symbol. Those cases can be covered by focused tests. Inspect the saved snapshot directly to verify that it contains unselected levels. The evidence above is from backtest logs.

## Trade entry plans

- For V1, consider a new entry when the symbol has an **unexpired tracked range** and passes the entry rules. The proposed entry gate allows a symbol that has since dropped out of `eligible_symbols`.
- A future **eligible-symbols-only** mode can additionally require current membership in `eligible_symbols`.
- During entry evaluation, inspect `self.tracked_ranges.get(symbol)` for the current range and `range.snapshot.levels` for all detected levels.
- Start with engine-managed positions and the trailing stop. Defer per-trade range storage until the bot is working. If added later, capture an owned copy of `TrackedRange` at order submission, attach it when the engine confirms a fill, discard the pending copy if the order is rejected, and clear the trade's copy when it closes.
