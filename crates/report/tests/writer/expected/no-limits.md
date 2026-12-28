# Checkout Q3

Performance tests of Web shop.

## Summary

We ran 2 tests between 3 March 2026 and 4 March 2026.

## How we tested

All times are in the time zone Europe/Zurich.

Run 1 ran on 3 March 2026 from 10:00 to 10:20, with up to 200 users.

Load test ran on 4 March 2026 from 10:00 to 10:20, with up to 200 users.

Averages and percentiles are exact, over every sample. They come from version 5 of our calculation.

## Results

### Run 1

| Action | Failed (%) | Requests | Average (s) | p90 (s) | p95 (s) | p99 (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Login | 0.0 | 1,500 | 0.90 | 1.62 | 1.98 | – |
| Login \> POST /api/session | 0.0 | 1,500 | 0.85 | 1.53 | 1.87 | – |
| Pay | 0.0 | 1,100 | 1.10 | 1.98 | 2.42 | – |
| Pay \> POST /api/orders | 0.0 | 1,100 | 0.70 | 1.26 | 1.54 | – |
| Delete the account | 0.0 | 12 | 2.00 | 3.60 | 4.40 | – |

### Load test

| Action | Failed (%) | Requests | Average (s) | p90 (s) | p95 (s) | p99 (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Login | 20.0 | 1,500 | 0.90 | 1.62 | 1.98 | – |
| Login \> POST /api/session | 20.0 | 1,500 | 0.85 | 1.53 | 1.87 | – |
| Pay | 27.3 | 1,100 | 1.10 | 1.98 | 2.42 | – |
| Pay \> POST /api/orders | 27.3 | 1,100 | 0.70 | 1.26 | 1.54 | – |
| Delete the account | 0.0 | 12 | 2.00 | 3.60 | 4.40 | – |
