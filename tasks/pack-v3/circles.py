# id: circles
# name: Circle packing, largest sum of radii
# split: heldout
# description: Write a Python module defining solve(n). Return a list of exactly n circles, each a tuple (x, y, r) of floats with r > 0, that lie entirely inside the unit square (r <= x <= 1 - r and r <= y <= 1 - r) and do not overlap (the distance between two centres is at least the sum of their radii). The circles may have different sizes. The goal is the largest possible sum of the n radii. solve is called for n = 26 and n = 31 and each call must return within 3 seconds or it scores zero. Use only the Python standard library. Score is 100 * sum(r) / sqrt(0.2887 * n) averaged over the two calls; the divisor is an upper bound from the densest possible packing, so 100 is not reachable. A plain grid of equal circles scores about 83; the best arrangements known score about 96. An invalid packing scores zero. Higher is better.
import json
import math
import os
import time

import candidate

# RSI_SEED_OFFSET changes the two values of n. A search always runs with 0 (26
# and 31 circles); the held-out check re-scores finished candidates on sizes no
# search step saw (29 and 34). None of the four is a perfect square, for which
# a plain grid is already close to the best known.
SEED_OFFSET = int(os.environ.get("RSI_SEED_OFFSET", "0"))

LIMIT = 3.0
EPS = 1e-9
SIZES = (26, 31) if SEED_OFFSET == 0 else (29, 34)

scores = []
notes = []
for n in SIZES:
    t = time.perf_counter()
    out = candidate.solve(n)
    dt = time.perf_counter() - t
    try:
        circles = [(float(x), float(y), float(r)) for x, y, r in out]
    except (TypeError, ValueError):
        circles = None
    problem = None
    if circles is None or len(circles) != n:
        problem = "need a list of exactly %d (x, y, r) tuples" % n
    else:
        for i, (x, y, r) in enumerate(circles):
            if not (math.isfinite(x) and math.isfinite(y) and math.isfinite(r)) or r <= 0:
                problem = "circle %d has a non-finite value or r <= 0" % i
                break
            if x - r < -EPS or x + r > 1 + EPS or y - r < -EPS or y + r > 1 + EPS:
                problem = "circle %d leaves the unit square" % i
                break
        if problem is None:
            for i in range(n):
                xi, yi, ri = circles[i]
                for j in range(i + 1, n):
                    xj, yj, rj = circles[j]
                    if math.hypot(xi - xj, yi - yj) < ri + rj - EPS:
                        problem = "circles %d and %d overlap" % (i, j)
                        break
                if problem:
                    break
    if problem:
        print("invalid packing for n = %d: %s" % (n, problem))
        print("RSI_METRIC_JSON=" + json.dumps({"status": "RUNTIME_ERROR", "score": 0.0}))
        raise SystemExit(0)
    if dt > LIMIT:
        notes.append("n = %d took %.2fs (limit %.1fs): scored 0" % (n, dt, LIMIT))
        scores.append(0.0)
        continue
    total = sum(r for _, _, r in circles)
    scores.append(100.0 * total / math.sqrt(0.2887 * n))
    notes.append("n = %d sum of radii %.4f (score %.2f) in %.2fs" % (n, total, scores[-1], dt))

print("\n".join(notes))
print("RSI_METRIC_JSON=" + json.dumps({"status": "SUCCESS", "score": round(sum(scores) / len(scores), 2)}))
