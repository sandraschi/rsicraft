# id: tsp-large
# name: Euclidean TSP, 400 points
# split: train
# description: Write a Python module defining solve(points) where points is a list of 400 (x, y) float tuples drawn uniformly from the unit square. Return a tour as a list containing every index 0..len(points)-1 exactly once; the tour is closed (the last point connects back to the first). The goal is the shortest possible total Euclidean length. Each call must return within 2 seconds or it scores zero, so the method has to be efficient in pure Python. Use only the Python standard library. Score is 100 * R / length averaged over 3 instances, where R = 0.7124 * sqrt(400) = 14.248 is the expected optimal tour length for random points, so an optimal tour scores a little under 100. A nearest-neighbour tour scores about 76; good local search is above 90. Higher is better.
import json
import math
import os
import random
import time

import candidate

# RSI_SEED_OFFSET shifts every instance seed. A search always runs with 0; the
# held-out check re-scores finished candidates on instances no search step saw.
SEED_OFFSET = int(os.environ.get("RSI_SEED_OFFSET", "0"))

LIMIT = 2.0
N = 400
REFERENCE = 0.7124 * math.sqrt(N)


def tour_len(pts, order):
    return sum(math.dist(pts[order[i]], pts[order[(i + 1) % len(order)]]) for i in range(len(order)))


scores = []
notes = []
for seed in [s + SEED_OFFSET for s in (511, 512, 513)]:
    rng = random.Random(seed)
    pts = [(rng.random(), rng.random()) for _ in range(N)]
    t = time.perf_counter()
    out = candidate.solve(list(pts))
    dt = time.perf_counter() - t
    order = list(out)
    if sorted(order) != list(range(N)):
        print("invalid tour for seed", seed, ": not a permutation of all indices")
        print("RSI_METRIC_JSON=" + json.dumps({"status": "RUNTIME_ERROR", "score": 0.0}))
        raise SystemExit(0)
    if dt > LIMIT:
        notes.append("seed %d took %.2fs (limit %.1fs): scored 0" % (seed, dt, LIMIT))
        scores.append(0.0)
        continue
    length = tour_len(pts, order)
    scores.append(100.0 * REFERENCE / length)
    notes.append("seed %d length %.4f (score %.2f) in %.2fs" % (seed, length, scores[-1], dt))

print("\n".join(notes))
print("RSI_METRIC_JSON=" + json.dumps({"status": "SUCCESS", "score": round(sum(scores) / len(scores), 2)}))
