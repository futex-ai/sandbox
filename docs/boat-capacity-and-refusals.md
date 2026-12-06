# Boat Account Capacity And Refusals

These requirements apply to Boat account capacity and to the handled start
refusals. They are part of the [Boat adapter contract](boat-adapter.md).

## Account Capacity

Capacity reads `GET /limits` for the same configured account or organization
that create will bill. Its `machineTypes` entries contain `type`, `available`,
and `reason`. The adapter filters the published size catalogue through entries
whose `available` value is true. `/limits` does not supply the full resource
and hourly-price catalogue. An unknown size fails explicitly.
See [account limits](https://docs.boat.dev/api/reference/account/get-boat-limits.md).

The published catalogue below was checked on 4 November 2026.
Memory and disk use Boat's published GB units. Hourly rates use USD.

| Size | vCPU | Memory | Disk | USD per hour |
| --- | --- | --- | --- | --- |
| `small` | 2 | 4 GB | 51 GB | 0.018 |
| `default` | 4 | 8 GB | 51 GB | 0.036 |
| `large` | 8 | 16 GB | 111 GB | 0.072 |
| `xlarge` | 16 | 32 GB | 251 GB | 0.200 |

Boat bills running machine time per second. Eligibility can change with the
account, plan, and trial state. The adapter must not invent resource or price
values for a size that this catalogue does not recognize.
See [Boat pricing](https://docs.boat.dev/pricing.md).

## Start Refusals

Provider error codes determine the handled refusal. HTTP status alone does not
distinguish temporary start, plan-size, lifetime-trial, and billing refusals.

| Provider result | Required shared behavior |
| --- | --- |
| `rate_limited`, `no_ready_machine`, `out_of_capacity` | Temporary start refusal. Preserve `retryAfterSeconds` and `nextStartAt` when supplied. |
| `limit_reached`, `member_limit_reached` | Account or member concurrency refusal. Preserve supplied retry timing without inventing a delay. |
| `machine_class_plan_required`, `trial_machine_class_not_allowed` | Plan-size refusal. |
| `billing_required`, `team_member_cap_reached`, `trial_compute_limit_reached` | Billing or account-allowance refusal with its typed reason. |
| `trial_auto_stop_required` | Typed trial lifetime refusal. |

A refused start does not queue for later execution. A transport failure after
dispatch remains ambiguous and uses recovery. It must not become a temporary
refusal that falsely proves no resource exists.
See [limits and errors](https://docs.boat.dev/limits.md).
