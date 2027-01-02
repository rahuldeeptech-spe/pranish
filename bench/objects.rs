struct Item {
    id: i64,
    name: String,
}

fn main() {
    let mut total = 0i64;
    for round in 0..200i64 {
        let mut items = Vec::new();
        for i in 0..10_000i64 {
            items.push(Item { id: i + round, name: format!("item {i}") });
        }
        for item in &items {
            total += item.id + item.name.len() as i64;
        }
    }
    println!("{total}");
}
