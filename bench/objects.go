package main

import "fmt"

type Item struct {
	id   int
	name string
}

func main() {
	total := 0
	for round := 0; round < 200; round++ {
		var items []Item
		for i := 0; i < 10000; i++ {
			items = append(items, Item{i + round, fmt.Sprintf("item %d", i)})
		}
		for _, item := range items {
			total += item.id + len(item.name)
		}
	}
	fmt.Println(total)
}
