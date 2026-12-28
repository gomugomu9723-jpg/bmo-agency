# agency/job_usage, agency/usage

The tokens the jobs spent. Only the owner's supervisors call these, and each call acts as the deployment: it reads
every job, whatever account or room it ran for.

A job's send reports what it spent as one figure, `tokenCount`, and, where its road reports them, apart as four
kinds: `inputTokens`, `outputTokens`, `cacheReadTokens` and `cacheWriteTokens`. A kind no send of the job reported
is null.

## agency/job_usage

Lists jobs newest first, each with what it spent, and the page's total.

- `room`: the room's chat id; every room where it is left out.
- `item`: the item's number; every item where it is left out.
- `limit`: how many jobs the page holds, 1 to 500; 50 where it is left out.
- `before`: a job's id; the page holds the jobs before it. Pass the last job's `id` of a page whose `more` is true
  to read the next one.

It answers `jobs`, each `id`, `itemId`, `roleName`, `agentName`, `roomId`, `state`, `startedAt` and `endedAt` (epoch
milliseconds, `endedAt` null while it runs), `tokenCount` and `usage`, the four kinds or null where it reported
none; `more`, whether older jobs lie beyond the page; and `total`, the page's `jobs`, `tokenCount` and each kind summed
over the jobs that reported it, null where none did.

## agency/usage

Totals what the jobs started in a span spent, grouped by one key, with the span's total.

- `groupBy`: `model` (the model the job's send went out on, where none is named), `agent` (the checkout it ran
  in), `repository`, `user` (the job's holder), `room`, `round` (the chat sends' runs, by the round they named),
  `account` (the person a run was for, `none` for the deployment's own) or `supply` (the supply source a run went
  out on).
- `from`: the span's first moment, a UTC day `2026-12-01` from its start or an RFC 3339 time with its offset,
  `2026-12-01T00:00:00+09:00`; thirty days before `to` where it is left out.
- `to`: the span's last moment, a UTC day to its last millisecond or an RFC 3339 time; now where it is left out.

A date that reads as neither, or a `from` later than `to`, is refused before agency is asked.

It answers `groups`, the most tokens first, each `key`, `tokens`, `jobs`, `firstAt`, `lastAt`, the four kinds summed
over the jobs that reported them apart, `unsplitJobs` and `unsplitTokens` (the jobs that spent tokens without
reporting any kind apart, and what they spent), `contextTokens` and `costUsd`, null where none reported a cost; a
`round` group carries `sends` too. `after` and `before` are the span in epoch milliseconds, both ends included.
`total` sums the groups: `jobs`, `sends` (null outside `round`), `tokens`, each kind (null where no group has it),
`unsplitJobs`, `unsplitTokens` and `costUsd`.

The tokens a job spent on average on a model is that group's `tokens` divided by its `jobs`.

`costUsd` is the spend priced at each model's list API price. It is not what a subscription actually charges: work
that went out on a subscription login costs its plan's fee, however many tokens it spent.
