# Pre-registration Threshold

The induction engine must meet the following thresholds before it is
considered pre-registered (ready for sustained production use).

## Threshold Conditions

1. **Consecutive 7 days of labeling**: The engine must produce at least
   5 labeled records per day for 7 consecutive calendar days without
   interruption.

2. **Voluntary continued use**: At the end of the 7-day period, the
   user must still be voluntarily using the system (no forced
   continuation, no explicit opt-out).

3. **No threshold modification after start**: Once the 7-day run
   begins, the threshold criteria cannot be changed. The git log must
   show zero modifications to this file after the run starts.

## Suspension Rule

If a major deadline or external event prevents normal use on a given
day, that day is excluded from the consecutive count. The count resumes
from the next qualifying day. The excluded day must be logged with a
brief reason (e.g., "deadline: product launch", "external: travel").

## Measurement

- "5 labeled records per day" means 5 bus records where `user_action`
  is `Accept`, `Reject`, or `Skip` (not `Null`).
- "Consecutive" means calendar days with no gaps other than the
  suspension rule above.
- "Voluntary continued use" is measured by the absence of an explicit
  opt-out action in the bus records.

## Status

Not started.
