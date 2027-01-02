package main

import "fmt"

func main() {
	n := 20000000
	crossed := make([]bool, n)
	count := 0
	for i := 2; i < n; i++ {
		if !crossed[i] {
			count++
			for j := i * i; j < n; j += i {
				crossed[j] = true
			}
		}
	}
	fmt.Println(count)
}
