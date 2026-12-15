//! Serde support for the Lexicon `bytes` type.
//!
//! The [data model](https://atproto.com/specs/data-model) encodes bytes as a byte string in
//! DAG-CBOR, and in JSON as an object whose single `$bytes` key holds base64:
//! `{"$bytes": "AQID"}`. Generated structs keep plain `Vec<u8>` and `Option<Vec<u8>>` fields and
//! select this module with `#[serde(with = "crate::types::bytes")]`.

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD_NO_PAD};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

const KEY: &str = "$bytes";

/// Like the reference implementation, accept base64 with or without padding, and write it
/// without.
const DECODER: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Serializes bytes as `{"$bytes": "<base64>"}` in human-readable formats such as JSON, and as a
/// byte string otherwise.
pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: BytesField,
    S: Serializer,
{
    value.serialize_bytes_field(serializer)
}

/// Deserializes bytes from a `$bytes` object, a byte string or a sequence of integers.
///
/// This relies on `Deserializer::deserialize_any`, so it needs a self-describing format such as
/// JSON or DAG-CBOR.
pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: BytesField,
    D: Deserializer<'de>,
{
    T::deserialize_bytes_field(deserializer)
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for Vec<u8> {}
    impl Sealed for Option<Vec<u8>> {}
}

/// Field types this module supports: `Vec<u8>` and `Option<Vec<u8>>`.
///
/// This trait is sealed: it cannot be implemented outside this crate.
pub trait BytesField: sealed::Sealed + Sized {
    #[doc(hidden)]
    fn serialize_bytes_field<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error>;
    #[doc(hidden)]
    fn deserialize_bytes_field<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error>;
}

impl BytesField for Vec<u8> {
    fn serialize_bytes_field<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Bytes(self).serialize(serializer)
    }

    fn deserialize_bytes_field<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        Ok(ByteBuf::deserialize(deserializer)?.0)
    }
}

impl BytesField for Option<Vec<u8>> {
    fn serialize_bytes_field<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_deref().map(Bytes).serialize(serializer)
    }

    fn deserialize_bytes_field<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        Ok(Option::<ByteBuf>::deserialize(deserializer)?.map(|bytes| bytes.0))
    }
}

struct Bytes<'a>(&'a [u8]);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry(KEY, &STANDARD_NO_PAD.encode(self.0))?;
            map.end()
        } else {
            serializer.serialize_bytes(self.0)
        }
    }
}

struct ByteBuf(Vec<u8>);

impl<'de> Deserialize<'de> for ByteBuf {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // `is_human_readable` cannot be trusted here: inside `#[serde(flatten)]`, as in
        // `crate::types::Object`, it is true even for DAG-CBOR. So accept every representation.
        deserializer.deserialize_any(ByteBufVisitor).map(ByteBuf)
    }
}

struct ByteBufVisitor;

impl<'de> Visitor<'de> for ByteBufVisitor {
    type Value = Vec<u8>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("bytes or an object with a base64 `$bytes` string")
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
        Ok(v.to_vec())
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> Result<Self::Value, E> {
        Ok(v)
    }

    // `serde_json` writes the bytes of an `Unknown` value as an array of integers.
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut bytes = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(byte) = seq.next_element()? {
            bytes.push(byte);
        }
        Ok(bytes)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut bytes = None;
        while let Some(key) = map.next_key::<String>()? {
            if key != KEY {
                return Err(de::Error::unknown_field(&key, &[KEY]));
            }
            if bytes.is_some() {
                return Err(de::Error::duplicate_field(KEY));
            }
            let encoded = map.next_value::<String>()?;
            bytes = Some(DECODER.decode(encoded).map_err(|error| {
                de::Error::custom(format_args!("invalid base64 in `{KEY}`: {error}"))
            })?);
        }
        bytes.ok_or_else(|| de::Error::missing_field(KEY))
    }
}

#[cfg(test)]
mod tests {
    use crate::com::atproto::label::defs::{Label, LabelData};
    use crate::com::atproto::label::query_labels;
    use crate::types::{TryFromUnknown, Unknown};
    use ipld_core::ipld::Ipld;
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Required {
        #[serde(with = "super")]
        data: Vec<u8>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Optional {
        #[serde(default, with = "super", skip_serializing_if = "Option::is_none")]
        data: Option<Vec<u8>>,
    }

    #[test]
    fn json_writes_unpadded_base64() {
        let value = Required { data: vec![1, 2] };
        assert_eq!(serde_json::to_value(&value).unwrap(), json!({ "data": { "$bytes": "AQI" } }));
    }

    #[test]
    fn json_reads_padded_and_unpadded_base64() {
        for encoded in ["AQI", "AQI="] {
            let value: Required =
                serde_json::from_value(json!({ "data": { "$bytes": encoded } })).unwrap();
            assert_eq!(value.data, [1, 2]);
        }
    }

    #[test]
    fn json_reads_integer_arrays() {
        let value: Required = serde_json::from_value(json!({ "data": [1, 2] })).unwrap();
        assert_eq!(value.data, [1, 2]);
    }

    #[test]
    fn json_rejects_other_objects() {
        assert!(serde_json::from_value::<Required>(json!({ "data": { "$link": "AQI" } })).is_err());
        assert!(serde_json::from_value::<Required>(json!({ "data": {} })).is_err());
    }

    #[test]
    fn json_rejects_invalid_base64() {
        for encoded in ["AQI==", "AQ I"] {
            let error =
                serde_json::from_value::<Required>(json!({ "data": { "$bytes": encoded } }))
                    .unwrap_err();
            assert!(error.to_string().contains("invalid base64 in `$bytes`"), "{error}");
        }
    }

    #[test]
    fn dag_cbor_uses_byte_strings() {
        let value = Required { data: vec![1, 2] };
        let cbor = serde_ipld_dagcbor::to_vec(&value).unwrap();
        // map(1), text(4) "data", bytes(2) 0x01 0x02
        assert_eq!(cbor, [0xa1, 0x64, b'd', b'a', b't', b'a', 0x42, 0x01, 0x02]);
        assert_eq!(serde_ipld_dagcbor::from_slice::<Required>(&cbor).unwrap(), value);
    }

    #[test]
    fn optional_field() {
        assert_eq!(serde_json::from_value::<Optional>(json!({})).unwrap(), Optional { data: None });
        assert_eq!(
            serde_json::from_value::<Optional>(json!({ "data": null })).unwrap(),
            Optional { data: None }
        );
        assert_eq!(serde_json::to_value(Optional { data: None }).unwrap(), json!({}));

        let value = Optional { data: Some(vec![1, 2]) };
        let json = serde_json::to_value(&value).unwrap();
        assert_eq!(json, json!({ "data": { "$bytes": "AQI" } }));
        assert_eq!(serde_json::from_value::<Optional>(json).unwrap(), value);
        let cbor = serde_ipld_dagcbor::to_vec(&value).unwrap();
        assert_eq!(serde_ipld_dagcbor::from_slice::<Optional>(&cbor).unwrap(), value);
    }

    // Generated structs are flattened into `Object`, where a deserializer reports itself as
    // human-readable even for DAG-CBOR.
    #[test]
    fn generated_object_round_trips() {
        let label: Label = LabelData {
            cid: None,
            cts: "2024-01-01T00:00:00.000Z".parse().unwrap(),
            exp: None,
            neg: None,
            sig: Some(vec![1, 2, 3]),
            src: "did:plc:ewvi7nxzyoun6zhxrhs64oiz".parse().unwrap(),
            uri: String::from("at://did:plc:ewvi7nxzyoun6zhxrhs64oiz/app.bsky.feed.post/3k"),
            val: String::from("spam"),
            ver: Some(1),
        }
        .into();

        let json = serde_json::to_value(&label).unwrap();
        assert_eq!(json["sig"], json!({ "$bytes": "AQID" }));
        assert_eq!(serde_json::from_value::<Label>(json).unwrap(), label);

        let cbor = serde_ipld_dagcbor::to_vec(&label).unwrap();
        // Reading accepts a `$bytes` map too, so check the encoding itself.
        let Ipld::Map(map) = serde_ipld_dagcbor::from_slice::<Ipld>(&cbor).unwrap() else {
            panic!("a label should encode as a map");
        };
        assert_eq!(map.get("sig"), Some(&Ipld::Bytes(vec![1, 2, 3])));
        assert_eq!(serde_ipld_dagcbor::from_slice::<Label>(&cbor).unwrap(), label);

        // `TryFromUnknown` converts through JSON, where the bytes of an `Unknown` are an array
        // of integers.
        let unknown: Unknown = serde_ipld_dagcbor::from_slice(&cbor).unwrap();
        assert_eq!(Label::try_from_unknown(unknown).unwrap(), label);
    }

    // What a labeler such as Ozone returns from `com.atproto.label.queryLabels`.
    #[test]
    fn signed_labels_read_from_json() {
        let output: query_labels::Output = serde_json::from_value(json!({
            "labels": [{
                "src": "did:plc:ewvi7nxzyoun6zhxrhs64oiz",
                "uri": "at://did:plc:ewvi7nxzyoun6zhxrhs64oiz/app.bsky.feed.post/3k",
                "val": "spam",
                "cts": "2024-01-01T00:00:00.000Z",
                "sig": { "$bytes": "AQID" }
            }]
        }))
        .unwrap();
        assert_eq!(output.labels[0].sig.as_deref(), Some(&[1, 2, 3][..]));
    }
}
