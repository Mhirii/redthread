# Checkout Q3

Performance tests of Web shop. **Internal version.**

## Summary

We ran 2 tests between 3 March 2026 and 4 March 2026.

2 of 2 checked actions broke an agreed limit in at least one test: Login and Pay.

Pay was furthest over: the error rate was 27.27%, and 1% is allowed.

Run 1: limits met. All 2 checked actions stayed within their limits, and 0% of requests failed.

Load test: limits not met. 2 of 2 checked actions went over a limit, and 23.08% of requests failed.

From Run 1 to Load test, failed requests rose from 0% to 23.08% and user actions over a limit rose from 0 to 2.

We found 1 cause: The index on sessions is missing.

## How we tested

All times are in the time zone Europe/Zurich.

Run 1 ran on 3 March 2026 from 10:00 to 10:20, with up to 200 users.

Load test ran on 4 March 2026 from 10:00 to 10:20, with up to 200 users.

The limits for every action: p90 2 s and errors 1%.

Averages and percentiles are exact, over every sample. They come from version 5 of our calculation.

## Results

### Run 1

Limits met.

| Action | Failed (%) | Requests | Average (s) | p90 (s) | p95 (s) | p99 (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Login | 0.0 | 1,500 | 0.90 | 1.62 | 1.98 | – |
| Login \> POST /api/session | 0.0 | 1,500 | 0.85 | 1.53 | 1.87 | – |
| Pay | 0.0 | 1,100 | 1.10 | 1.98 | 2.42 | – |
| Pay \> POST /api/orders | 0.0 | 1,100 | 0.70 | 1.26 | 1.54 | – |
| Delete the account | 0.0 | 12 | 2.00 | 3.60 | 4.40 | – |

### Load test

Limits not met.

From 10:08 to 10:13, the error rate of POST /api/session reached 40%. 1% is allowed.

It failed 120 times, most often with 503 Service Unavailable. 300 later requests that need it failed too.

Pay became slower with more users, from about 120 on.

Compared with Run 1, Pay was 34% slower.

Compared with Run 1, Login was 20% faster.

Delete the account had too few samples to judge.

| Action | Failed (%) | Requests | Average (s) | p90 (s) | p95 (s) | p99 (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Login | **20.0** | 1,500 | 0.90 | 1.62 | 1.98 | – |
| Login \> POST /api/session | 20.0 | 1,500 | 0.85 | 1.53 | 1.87 | – |
| Pay | **27.3** | 1,100 | 1.10 | 1.98 | 2.42 | – |
| Pay \> POST /api/orders | 27.3 | 1,100 | 0.70 | 1.26 | 1.54 | – |
| Delete the account | 0.0 | 12 | 2.00 | 3.60 | 4.40 | – |

Numbers in bold are over an agreed limit.

## Findings

### 1. The index on sessions is missing

Login fails: errors 40%, and 1% is allowed.

Every login waits for a connection, and gives up after 5 s.

Each login reads the whole table of sessions.  
It grows with every login.

## Recommendations

### 1. Add the index

Index \`sessions.user\_id\`.

Status: Not done yet.

Effort: 2 days.

It fixes: The index on sessions is missing.

| What | Before | After |
| --- | --- | --- |
| Connections | 10 | 50 |
