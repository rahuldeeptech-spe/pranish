class Item:
    __slots__ = ("id", "name")

    def __init__(self, id, name):
        self.id = id
        self.name = name


total = 0
for round in range(200):
    items = [Item(i + round, f"item {i}") for i in range(10_000)]
    for item in items:
        total += item.id + len(item.name)
print(total)
