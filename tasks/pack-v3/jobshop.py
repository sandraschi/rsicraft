# id: jobshop
# name: Job-shop scheduling
# split: train
# description: Write a Python module defining solve(jobs). jobs is a list of jobs; each job is a list of (machine, duration) operations that must run in the given order. A machine runs one operation at a time and a job runs one operation at a time. Return an operation order: a list of job indices in which job j appears exactly len(jobs[j]) times. The k-th occurrence of j schedules the k-th operation of job j at the earliest time at which both its machine and its job are free, given everything scheduled before it in the list. The goal is the smallest makespan (the time the last operation ends). Instances have 20 jobs on 10 machines (200 operations) with durations from 1 to 99. Each call must return within 2 seconds or it scores zero. Use only the Python standard library. Score is 100 * LB / makespan averaged over 3 instances, where LB is a lower bound on the makespan (the longest job or the busiest machine, whichever is larger). A simple dispatching rule scores around 65 to 75; 100 would mean the bound itself, which is usually not reachable. Higher is better.
import json
import os
import random
import time

import candidate

# RSI_SEED_OFFSET shifts every instance seed. A search always runs with 0; the
# held-out check re-scores finished candidates on instances no search step saw.
SEED_OFFSET = int(os.environ.get("RSI_SEED_OFFSET", "0"))

LIMIT = 2.0
N_JOBS = 20
N_MACHINES = 10


def make(seed):
    rng = random.Random(seed)
    jobs = []
    for _ in range(N_JOBS):
        machines = list(range(N_MACHINES))
        rng.shuffle(machines)
        jobs.append([(m, rng.randint(1, 99)) for m in machines])
    return jobs


def lower_bound(jobs):
    longest_job = max(sum(d for _, d in job) for job in jobs)
    load = [0] * N_MACHINES
    for job in jobs:
        for m, d in job:
            load[m] += d
    return max(longest_job, max(load))


def makespan(jobs, order):
    next_op = [0] * len(jobs)
    job_free = [0] * len(jobs)
    machine_free = [0] * N_MACHINES
    for j in order:
        m, d = jobs[j][next_op[j]]
        start = max(job_free[j], machine_free[m])
        job_free[j] = machine_free[m] = start + d
        next_op[j] += 1
    return max(job_free)


scores = []
notes = []
for seed in [s + SEED_OFFSET for s in (71, 72, 73)]:
    jobs = make(seed)
    t = time.perf_counter()
    out = candidate.solve([list(job) for job in jobs])
    dt = time.perf_counter() - t
    order = list(out)
    counts = [0] * N_JOBS
    valid = len(order) == N_JOBS * N_MACHINES
    if valid:
        for j in order:
            if not isinstance(j, int) or j < 0 or j >= N_JOBS:
                valid = False
                break
            counts[j] += 1
    if not valid or any(c != N_MACHINES for c in counts):
        print("invalid order for instance", seed, ": need", N_JOBS * N_MACHINES, "job indices, each job exactly", N_MACHINES, "times")
        print("RSI_METRIC_JSON=" + json.dumps({"status": "RUNTIME_ERROR", "score": 0.0}))
        raise SystemExit(0)
    if dt > LIMIT:
        notes.append("instance %d took %.2fs (limit %.1fs): scored 0" % (seed, dt, LIMIT))
        scores.append(0.0)
        continue
    lb = lower_bound(jobs)
    ms = makespan(jobs, order)
    scores.append(100.0 * lb / ms)
    notes.append("instance %d makespan %d (lower bound %d, score %.2f) in %.2fs" % (seed, ms, lb, scores[-1], dt))

print("\n".join(notes))
print("RSI_METRIC_JSON=" + json.dumps({"status": "SUCCESS", "score": round(sum(scores) / len(scores), 2)}))
