use std::collections::{HashMap, HashSet};

use apsa_codec::{Decode, Encode, Error, from_slice, to_vec};

fn roundtrip<T>(value: &T) -> Result<(), Error>
where
    T: Encode + for<'de> Decode<'de> + PartialEq + std::fmt::Debug,
{
    let bytes = to_vec(value);
    let decoded: T = from_slice(&bytes)?;
    assert_eq!(&decoded, value);
    Ok(())
}

#[test]
fn hash_collections_roundtrip() -> Result<(), Error> {
    roundtrip(&HashSet::from([1u32, 2, 3]))?;
    roundtrip(&HashMap::from([(1u32, String::from("a")), (2, String::from("b"))]))?;
    Ok(())
}
