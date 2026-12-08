use apsa_codec::Encode;

#[derive(Encode)]
struct Row<const N: usize> {
    items: [u8; N],
}

fn main() {}
