use std::fs::File;
use std::io::{BufRead, BufReader};

fn main() {
    let file = File::open("data/mongodb/tab_shop.json").unwrap();
    let reader = BufReader::new(file);
    for (i, line) in reader.lines().enumerate() {
        if i >= 2 {
            break;
        }
        let l = line.unwrap();
        println!("Line {}: length={}", i, l.len());
    }
}
