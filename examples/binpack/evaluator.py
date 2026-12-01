# Evaluator for the bring-your-own-function example. It imports the candidate
# module, calls solve() on a few instances and prints one RSI_METRIC_JSON line.
import json
import math
import os
import random
import time

import candidate

# The search always runs with 0. `rsicraft holdout` and `rsicraft optimize` set
# another value to score finished programs on instances the search never saw.
SEED_OFFSET = int(os.environ.get("RSI_SEED_OFFSET", "0"))

LIMIT = 2.0
CAPACITY = 1000
N_ITEMS = 300

scores = []
notes = []
for seed in [s + SEED_OFFSET for s in (1, 2, 3)]:
    rng = random.Random(seed)
    sizes = [rng.randint(150, 700) for _ in range(N_ITEMS)]
    t = time.perf_counter()
    out = candidate.solve(list(sizes), CAPACITY)
    dt = time.perf_counter() - t
    bins = [list(b) for b in out]
    used = sorted(i for b in bins for i in b)
    if used != list(range(N_ITEMS)):
        print("invalid packing for instance", seed, ": every item index must appear in exactly one bin")
        print("RSI_METRIC_JSON=" + json.dumps({"status": "RUNTIME_ERROR", "score": 0.0}))
        raise SystemExit(0)
    if any(sum(sizes[i] for i in b) > CAPACITY for b in bins):
        print("invalid packing for instance", seed, ": a bin is over capacity")
        print("RSI_METRIC_JSON=" + json.dumps({"status": "RUNTIME_ERROR", "score": 0.0}))
        raise SystemExit(0)
    if dt > LIMIT:
        notes.append("instance %d took %.2fs (limit %.1fs): scored 0" % (seed, dt, LIMIT))
        scores.append(0.0)
        continue
    n_bins = sum(1 for b in bins if b)
    bound = math.ceil(sum(sizes) / CAPACITY)
    scores.append(100.0 * bound / n_bins)
    notes.append("instance %d: %d bins (lower bound %d, score %.2f) in %.2fs" % (seed, n_bins, bound, scores[-1], dt))

print("\n".join(notes))
print("RSI_METRIC_JSON=" + json.dumps({"status": "SUCCESS", "score": round(sum(scores) / len(scores), 2)}))
