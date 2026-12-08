use apsa_codec::Encode;

#[derive(Encode)]
struct Row {
    #[codec(default)]
    value: Option<u32>,
}

fn main() {}
