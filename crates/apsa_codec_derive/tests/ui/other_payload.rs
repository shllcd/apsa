use apsa_codec::Encode;

#[derive(Encode)]
enum Kind {
    #[codec(other)]
    Unknown(u32, u32),
    Known,
}

fn main() {}
