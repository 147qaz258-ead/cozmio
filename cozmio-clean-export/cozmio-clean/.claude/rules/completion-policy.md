# Completion Policy

Before claiming completion:
1. Run the relevant verification.
2. Record result in `verification/last_result.json`.
3. Update `feature_list.json`.
4. Update `claude-progress.txt`.
5. State remaining risks, if any.

Do not mark a task complete if:
- verification was not run
- verification failed
- evidence is missing
- UI behavior was inferred but not observed
- model output quality was judged without samples