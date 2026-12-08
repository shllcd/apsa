use apsa_codec::Encode;

#[derive(Encode)]
struct Row {
    #[codec(skip, with = "hex")]
    value: u32,
}

fn main() {}
