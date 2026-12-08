use apsa_codec::Encode;

#[derive(Encode)]
union Pair {
    left: u32,
    right: u32,
}

fn main() {}
