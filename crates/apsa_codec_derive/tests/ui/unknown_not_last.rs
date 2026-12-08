use apsa_codec::{Encode, Unknown};

#[derive(Encode)]
struct Row {
    id: u32,
    #[codec(unknown)]
    rest: Unknown,
    later: u32,
}

fn main() {}
