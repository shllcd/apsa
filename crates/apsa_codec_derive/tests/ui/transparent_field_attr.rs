use apsa_codec::Encode;

#[derive(Encode)]
#[codec(transparent)]
struct Value(#[codec(skip)] u32);

fn main() {}
