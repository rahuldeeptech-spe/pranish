counts = {}
for i in range(2_000_000):
    word = f"w{i * 7 % 50_000}"
    counts[word] = counts.get(word, 0) + 1
print(len(counts), counts.get("w7", 0))
