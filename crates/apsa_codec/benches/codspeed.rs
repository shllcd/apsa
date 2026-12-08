use apsa_codec::{Decode, Encode, SeqRef, encode_into, from_slice, to_vec};
use divan::{Bencher, black_box};

fn main() {
    divan::main();
}

#[derive(Debug, Clone, PartialEq, Encode, Decode)]
#[codec(crate = "apsa_codec")]
struct Sample {
    id: u64,
    name: String,
    tags: Vec<u32>,
    payload: Vec<u8>,
    score: f64,
    enabled: bool,
}

fn sample() -> Sample {
    Sample {
        id: 42,
        name: "apsa".to_owned(),
        tags: (0..16).collect(),
        payload: (0..256).map(|index| index as u8).collect(),
        score: 1.5,
        enabled: true,
    }
}

fn payload() -> Vec<u8> {
    (0..1024).map(|index| index as u8).collect()
}

#[divan::bench]
fn encode_sample_to_vec(bencher: Bencher) {
    let value = sample();
    bencher.bench_local(|| to_vec(black_box(&value)));
}

#[divan::bench]
fn encode_sample_into(bencher: Bencher) {
    let value = sample();
    let mut buffer = Vec::with_capacity(1024);
    bencher.bench_local(|| {
        buffer.clear();
        encode_into(black_box(&value), &mut buffer);
    });
}

#[divan::bench]
fn decode_sample(bencher: Bencher) {
    let bytes = to_vec(&sample());
    bencher.bench_local(|| from_slice::<Sample>(black_box(&bytes)));
}

#[divan::bench]
fn encode_vec_u8(bencher: Bencher) {
    let value = payload();
    bencher.bench_local(|| to_vec(black_box(&value)));
}

#[divan::bench]
fn decode_vec_u8(bencher: Bencher) {
    let bytes = to_vec(&payload());
    bencher.bench_local(|| from_slice::<Vec<u8>>(black_box(&bytes)));
}

#[divan::bench]
fn decode_seq_ref(bencher: Bencher) {
    let bytes = to_vec(&payload());
    bencher.bench_local(|| from_slice::<SeqRef<'_, u8>>(black_box(&bytes)));
}

#[divan::bench]
fn decode_borrowed_str(bencher: Bencher) {
    let bytes = to_vec("apsa codec");
    bencher.bench_local(|| from_slice::<&str>(black_box(&bytes)));
}
