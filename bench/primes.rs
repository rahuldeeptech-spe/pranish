fn main() {
    let n = 20_000_000usize;
    let mut crossed = vec![false; n];
    let mut count = 0;
    for i in 2..n {
        if !crossed[i] {
            count += 1;
            let mut j = i * i;
            while j < n {
                crossed[j] = true;
                j += i;
            }
        }
    }
    println!("{count}");
}
