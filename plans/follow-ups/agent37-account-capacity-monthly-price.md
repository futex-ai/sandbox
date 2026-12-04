# Shared prices cannot hold Agent37 monthly rates

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. It records decision 4 of the
  Agent37 adapter plan, "Account capacity", of 2 December 2026.
- **Location:** `crates/sandbox-interface/src/capacity.rs:49-83`,
  `crates/sandbox-interface/src/capability_account_capacity.rs:11-16`,
  `docs/sandbox-contract.md:45`, `docs/sandbox-contract.md:65-68`,
  `crates/sandbox-boat/src/catalogue.rs:34-40`,
  `docs/agent37-adapter.md:24`, `docs/agent37-adapter.md:920`.
- **Reason:** The Agent37 adapter plan allowed no change of the shared
  interface types, so the capability stayed a documented gap.

- **Terms:**
  - **Account capacity:** the shared capability `SandboxAccountCapacity`. It
    lists the sizes that the configured account can start, each with its
    resources and its price.
  - **Shape:** one Agent37 size, named as vCPU x GB of memory: `2x4`, `4x8`,
    `4x16`, `4x32`, and `8x64`. Only the `vm` and `performance` types offer
    `8x64`.
- **Background:**
  - Each `SandboxSizeOffer` holds an `hourly_price: SandboxPrice`
    (`capacity.rs:49-56`). A `SandboxPrice` holds an `ExactDecimal` amount, a
    currency, and a `SandboxPriceUnit` (`:58-76`). `ExactDecimal` is a
    coefficient over a power of ten. `SandboxPriceUnit` has one variant,
    `Hour` (`:78-83`).
  - `docs/sandbox-contract.md:65-68` says that each offer gives an hourly
    price with an explicit currency and billing unit, and that an adapter must
    not invent resource amounts or prices. The trait comment says "Returns
    only eligible sizes with known resource amounts and hourly prices"
    (`capability_account_capacity.rs:11`).
  - Boat reports exact hourly prices with `SandboxPriceUnit::Hour`
    (`crates/sandbox-boat/src/catalogue.rs:34-40`).
  - Agent37 publishes monthly rates: $0.80 per vCPU, $0.70 per GB of memory,
    and $0.09 per GB of disk, each per month. `vm` costs 2.5 times the
    compute rate and `performance` 4 times, and the disk rate stays the same.
  - At the default disks of 4, 6, 12, and 24 GB, the shapes `2x4`, `4x8`,
    `4x16`, and `4x32` cost $4.76, $9.34, $15.48, and $27.76 per month on the
    `default` type.
  - Agent37 meters each minute at the monthly price divided by 730 hours and
    by 60. 730 has the prime factor 73, so most hourly rates have no finite
    decimal. For example, $4.76 / 730 = $0.0065205479452..., which repeats
    without end.
  - Each Agent37 profile sets its own disk size, so the price of a shape
    depends on the profile. Agent37's own error text quotes a rounded hourly
    rate, so it publishes no exact one.
  - Decision 4 of 2 December 2026 left `SandboxAccountCapacity` out of the
    Agent37 adapter. It rejected a rounded hourly price, which invents a
    price, and a deployment price table, which still cannot hold the exact
    rate.
- **Problem:** The shared price type cannot hold Agent37's published price
  exactly, so the Agent37 adapter cannot implement account capacity without
  an invented price.
- **Impact if no action:** A consumer cannot list Agent37 sizes with prices
  through the shared capability. Each deployment must keep the prices in its
  own configuration.
- **Root question:** How can a shared size offer carry Agent37's published
  price exactly?
- **Options:**
  - **A.** Keep the gap. Effort: Small.
  - **B.** Add a monthly unit to `SandboxPriceUnit`, defined as 730 hours,
    and rename `hourly_price` to `price`. Agent37 then reports exact monthly
    prices, such as $5.30 per month for `2x4` with a 10 GB disk on
    `default`. Effort: Medium.
    - Cost: a breaking interface change. Boat, its tests, the contract text,
      and each consumer that reads `hourly_price` change. A consumer that
      compares providers must convert the units.
  - **C.** Add a rational amount, a numerator over a denominator, beside
    `ExactDecimal`, and keep the hourly unit. Agent37 then reports the exact
    monthly price divided by 730 hours. Effort: Medium.
    - Cost: a breaking interface change, and each consumer must handle a
      second amount type.
- **Left out:**
  - A rounded hourly price: it breaks the rule of
    `docs/sandbox-contract.md:68` that an adapter must not invent prices.
  - A deployment price table: it still cannot hold the exact hourly rate, as
    decision 4 says.
- **Wider fix:** B. A unit that each provider publishes in keeps every price
  exact without a new amount type.
- **Previous examples:** None found. Boat publishes exact hourly prices.
- **Recommendation:** B. It reports the price in the unit that Agent37
  publishes and keeps one amount type.
- **Action:** ask the user, because B changes the shared interface types and
  the contract sentence on hourly prices, and no recorded user decision
  covers that change.
