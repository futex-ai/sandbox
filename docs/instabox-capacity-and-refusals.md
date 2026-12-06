# InstaBox Account Capacity And Refusals

Status: This part is not built yet:
[the typed refusal of the daily start cap](../plans/follow-ups/instabox-refusals-ignore-reason.md).

These requirements apply to InstaBox account capacity and to the refusals of
a create or a resume. They are part of the
[InstaBox adapter contract](instabox-adapter.md).

## Account Capacity

Capacity reads `allowedSpecs` from `GET /v1/me`. The answer describes the
workspace of the configured key, which pays for every create of the key. Each
offer reports the vCPUs, the memory, and the `persistentDiskGiB` disk of the
size. The hourly price in USD is the vCPU count times 0.004 plus the memory in
GiB times 0.00225. Memory in GiB is `memMiB` divided by 1,024. No InstaBox
route returns a price, so these unit prices come from the pricing page on 1
December 2026. The price leaves out monthly credits, extra disk, egress, and
the Free plan, which InstaBox does not bill. Capacity leaves out a size with
GPUs, because an adapter create cannot select a GPU, and it never invents a
price for such a size. See
[pricing](https://instabox.sh/docs/account/pricing.md) and
[limits](https://instabox.sh/docs/account/limits.md).

## Start Refusals

InstaBox error codes decide the handled refusal of a create or a resume:

| InstaBox result | Required shared behaviour |
| --- | --- |
| `rate_limited`, or a `429` with the reason `extra_starts_daily_cap` | Temporary refusal with the `RateLimited` reason. Keep `retryAfterSeconds` or `Retry-After`. |
| `no_capacity` | Temporary refusal with the `OutOfCapacity` reason. Keep the supplied retry timing. |
| `template_unavailable`, `kernel_unavailable` | Temporary refusal with the `NoReadyMachine` reason. Keep the supplied retry timing. |
| `concurrency_limit` | Temporary refusal with the `AccountConcurrencyLimit` reason. Keep supplied retry timing, and invent no delay. |
| `quota_exceeded` | Temporary refusal with the shared reason for an account quota with an unspecified limit, because InstaBox marks the code retryable. The code covers several limits, such as the machine count and stored data, and only its `message` names the limit. Keep the supplied retry timing, and invent no delay. |
| `credit_exhausted` | Billing refusal with the `TrialComputeLimitReached` reason. |
| Every other `402` code | Billing refusal with the `BillingRequired` reason. |
| `template_not_allowed`, `template_job_only` | Plan-size refusal with the `PlanRequired` reason. |
| `template_limit` | Temporary refusal with the shared reason for a template limit, because the limit clears when machines of that template are deleted. Keep the supplied retry timing, and invent no delay. |
| `spec_not_allowed` | For a create, the classification below. For a resume, a plan-size refusal with the `PlanRequired` reason and no read, because a resume names no size. |

After a definitive `spec_not_allowed` refusal of a create, the adapter reads
`GET /v1/me` once, and the snapshot when the create named one. It classifies
the refusal with `allowedSpecs`, `alwaysOnAllowed`, and `idleChoicesSeconds`:

- A size outside `allowedSpecs`, or other than the size of a `sizeLocked`
  snapshot, gives a plan-size refusal with the `PlanRequired` reason.
- A one-shot create with `alwaysOnAllowed: false` gives
  `TrialAutoStopRequired`.
- An idle timeout outside the range from the first to the last entry of
  `idleChoicesSeconds` gives `TrialAutoStopRequired`, the closest shared type.

When a read fails, or the facts show no cause, the status rule applies. A
`400` gives a plan-size refusal with `PlanRequired`. A `403` gives
`TrialAutoStopRequired` for a one-shot template create of 4 vCPUs and 8 GiB,
and a plan-size refusal with `PlanRequired` otherwise. A create from a
snapshot gets the plan-size refusal. InstaBox can refuse such a create with
`403 spec_not_allowed` when the plan does not offer the size of a `sizeLocked`
snapshot. The reads come only after a definitive refusal, because the shared
contract forbids a fallible read before a create. The adapter uses the plan
facts instead of the request alone, one type for every code, or a
delivery-ambiguous result, because sizes, admin grants, and size-locked
snapshots change.
