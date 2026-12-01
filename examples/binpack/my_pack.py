def solve(sizes, capacity):
    """My current packing: put each item into the open bin, start a new bin when it does not fit."""
    bins = [[]]
    room = capacity
    for i, size in enumerate(sizes):
        if size > room:
            bins.append([])
            room = capacity
        bins[-1].append(i)
        room -= size
    return bins
