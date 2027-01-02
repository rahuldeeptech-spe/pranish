package main

import "fmt"

func main() {
	counts := map[string]int{}
	for i := 0; i < 2000000; i++ {
		counts[fmt.Sprintf("w%d", i*7%50000)]++
	}
	fmt.Println(len(counts), counts["w7"])
}
