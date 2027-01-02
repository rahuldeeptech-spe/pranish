use std::collections::HashMap;

fn main() {
    let mut counts: HashMap<String, i64> = HashMap::new();
    for i in 0..2_000_000i64 {
        let word = format!("w{}", i * 7 % 50_000);
        *counts.entry(word).or_insert(0) += 1;
    }
    println!("{} {}", counts.len(), counts.get("w7").copied().unwrap_or(0));
}
