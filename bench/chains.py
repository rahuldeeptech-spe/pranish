best = 0
start = 0
for i in range(1, 3_000_000):
    x = i
    steps = 1
    while x != 1:
        x = x // 2 if x % 2 == 0 else 3 * x + 1
        steps += 1
    if steps > best:
        best = steps
        start = i
print(start, best)
