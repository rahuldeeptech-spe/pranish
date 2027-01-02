fn main() {
    let (mut best, mut start) = (0, 0);
    for i in 1..3_000_000i64 {
        let (mut x, mut steps) = (i, 1);
        while x != 1 {
            x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 };
            steps += 1;
        }
        if steps > best {
            best = steps;
            start = i;
        }
    }
    println!("{start} {best}");
}
