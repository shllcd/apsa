use apsa_codec::Encode;

#[derive(Encode)]
enum Kind {
    Left = 1 + 1,
    Right,
}

fn main() {}
