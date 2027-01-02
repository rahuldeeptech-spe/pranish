package main

import "fmt"

func main() {
	best, start := 0, 0
	for i := 1; i < 3000000; i++ {
		x, steps := i, 1
		for x != 1 {
			if x%2 == 0 {
				x /= 2
			} else {
				x = 3*x + 1
			}
			steps++
		}
		if steps > best {
			best, start = steps, i
		}
	}
	fmt.Println(start, best)
}
