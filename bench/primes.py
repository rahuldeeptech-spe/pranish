n = 20_000_000
crossed = bytearray(n)
count = 0
for i in range(2, n):
    if not crossed[i]:
        count += 1
        j = i * i
        while j < n:
            crossed[j] = 1
            j += i
print(count)
