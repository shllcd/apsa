use apsa_codec::Encode;

#[derive(Encode)]
#[codec(transparent)]
enum Value {
    One(u32),
}

fn main() {}
