use apsa_codec::Encode;

#[derive(Encode)]
#[codec(transparent)]
struct Pair(u32, u32);

fn main() {}
