//! Turns what serializes into a [`Packer`]'s words.

use rustc_hash::FxHashMap;
use serde::{Serialize, Serializer, ser};

use super::{
    BLOB_FIELDS, Error, FALSE, KEPT, KEPT_BLOB, LIMIT, NULL, Packer, TAG_SHIFT, TRUE, Tag, length,
    word,
};

/// The keys objects have, in order, as a tree: a shape is its last key, after the shape of the
/// keys before it.
#[derive(Default)]
pub(super) struct Shapes {
    /// Each shape's parent and the string its key is, the first with neither.
    links: Vec<[u32; 2]>,
    /// The shape that last followed each, which the next object likely has too.
    followed: Vec<u32>,
    /// Whether each ends with a field that names a blob.
    names_blob: Vec<bool>,
    after: FxHashMap<[u32; 2], u32>,
}

/// The shape of an object without keys.
const EMPTY: u32 = 0;

impl Shapes {
    pub(super) fn len(&self) -> usize {
        self.links.len()
    }

    pub(super) fn since(&self, sent: usize) -> &[u32] {
        self.links[sent..].as_flattened()
    }
}

/// A list or an object being written.
pub(super) struct Open<'p, 'b> {
    packer: &'p mut Packer<'b>,
    start: usize,
    /// The object's shape so far; none for a list.
    shape: Option<u32>,
    /// The name of the variant that holds it, an object of its own around it.
    variant: Option<&'static str>,
}

impl<'b> Packer<'b> {
    fn open(&mut self, shape: Option<u32>) -> Open<'_, 'b> {
        if self.shapes.links.is_empty() {
            self.shapes.links.push([EMPTY, NULL]);
            self.shapes.followed.push(EMPTY);
            self.shapes.names_blob.push(false);
        }
        let start = self.open.len();
        self.open.push(0);
        Open {
            packer: self,
            start,
            shape,
            variant: None,
        }
    }

    /// The shape of an object with one more key.
    fn shape_after(&mut self, shape: u32, key: &str) -> Result<u32, Error> {
        let likely = self.shapes.followed[shape as usize];
        if likely != EMPTY {
            let [_, known] = self.shapes.links[likely as usize];
            if self.strings.get(known as usize) == key.as_bytes() {
                return Ok(likely);
            }
        }
        let names_blob = BLOB_FIELDS.contains(&key);
        let key = length(self.strings.intern(key.as_bytes()))?;
        let next = length(self.shapes.links.len())?;
        let after = *self.shapes.after.entry([shape, key]).or_insert(next);
        if after == next {
            self.shapes.links.push([shape, key]);
            self.shapes.followed.push(EMPTY);
            self.shapes.names_blob.push(names_blob);
        }
        self.shapes.followed[shape as usize] = after;
        Ok(after)
    }

    /// The blob a field's word names by index, or the word itself for one the document lacks.
    fn blob(&mut self, named: u32) -> Result<u32, Error> {
        let index = named & (LIMIT - 1);
        let blob = self.blobs.and_then(|blobs| blobs.get(index));
        let Some(blob) = blob.filter(|_| named >> TAG_SHIFT == Tag::Integer as u32) else {
            return Ok(named);
        };
        if let Some(&written) = self.blob_at.get(&(index, self.kept)) {
            return Ok(written);
        }
        let bytes = word(Tag::Bytes, self.bytes.intern(blob))?;
        let written = if self.kept {
            self.variant(KEPT_BLOB, bytes)?
        } else {
            bytes
        };
        self.blob_at.insert((index, self.kept), written);
        Ok(written)
    }

    /// An object whose one field is a variant's name.
    fn variant(&mut self, name: &'static str, held: u32) -> Result<u32, Error> {
        let mut open = self.open(Some(EMPTY));
        open.named(name)?;
        open.packer.open.push(held);
        open.close()
    }
}

impl Open<'_, '_> {
    fn named(&mut self, key: &str) -> Result<(), Error> {
        let shape = self.shape.ok_or(Error::Key)?;
        self.shape = Some(self.packer.shape_after(shape, key)?);
        Ok(())
    }

    fn value(&mut self, value: &(impl Serialize + ?Sized)) -> Result<(), Error> {
        let mut word = value.serialize(Writer(self.packer))?;
        if let Some(shape) = self.shape
            && self.packer.shapes.names_blob[shape as usize]
        {
            word = self.packer.blob(word)?;
        }
        self.packer.open.push(word);
        Ok(())
    }

    fn close(self) -> Result<u32, Error> {
        let Self {
            packer,
            start,
            shape,
            variant,
        } = self;
        let head = match shape {
            Some(shape) => word(Tag::Object, shape as usize)?,
            None => word(Tag::List, packer.open.len() - start - 1)?,
        };
        packer.open[start] = head;
        // `row` takes the outermost from here.
        if start == 0 && variant.is_none() {
            return Ok(head);
        }
        let held = word(Tag::Value, packer.values.intern(&packer.open[start..]))?;
        packer.open.truncate(start);
        match variant {
            Some(name) => packer.variant(name, held),
            None => Ok(held),
        }
    }
}

macro_rules! numbers {
    ($($method:ident: $number:ty),*) => {
        $(fn $method(self, value: $number) -> Result<u32, Error> {
            self.serialize_f64(value.into())
        })*
    };
}

/// Serializes into a packer, giving the word for the value.
pub(super) struct Writer<'p, 'b>(pub(super) &'p mut Packer<'b>);

impl<'p, 'b> Serializer for Writer<'p, 'b> {
    type Ok = u32;
    type Error = Error;
    type SerializeSeq = Open<'p, 'b>;
    type SerializeTuple = Open<'p, 'b>;
    type SerializeTupleStruct = Open<'p, 'b>;
    type SerializeTupleVariant = Open<'p, 'b>;
    type SerializeMap = Open<'p, 'b>;
    type SerializeStruct = Open<'p, 'b>;
    type SerializeStructVariant = Open<'p, 'b>;

    numbers! {
        serialize_i8: i8, serialize_i16: i16, serialize_i32: i32,
        serialize_u8: u8, serialize_u16: u16, serialize_u32: u32, serialize_f32: f32
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a host reads every number as 64-bit floating point, as it does from JSON"
    )]
    fn serialize_i64(self, value: i64) -> Result<u32, Error> {
        self.serialize_f64(value as f64)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a host reads every number as 64-bit floating point, as it does from JSON"
    )]
    fn serialize_u64(self, value: u64) -> Result<u32, Error> {
        self.serialize_f64(value as f64)
    }

    fn serialize_f64(self, value: f64) -> Result<u32, Error> {
        if self.0.key_of.is_some() {
            return self.serialize_str(&value.to_string());
        }
        self.0.number(value)
    }

    fn serialize_bool(self, value: bool) -> Result<u32, Error> {
        Ok(if value { TRUE } else { FALSE })
    }

    fn serialize_char(self, value: char) -> Result<u32, Error> {
        self.serialize_str(value.encode_utf8(&mut [0; 4]))
    }

    fn serialize_str(self, value: &str) -> Result<u32, Error> {
        match self.0.key_of.take() {
            Some(shape) => self.0.shape_after(shape, value),
            None => self.0.string(value),
        }
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<u32, Error> {
        word(Tag::Bytes, self.0.bytes.intern(value))
    }

    fn serialize_none(self) -> Result<u32, Error> {
        Ok(NULL)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<u32, Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<u32, Error> {
        Ok(NULL)
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<u32, Error> {
        Ok(NULL)
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
    ) -> Result<u32, Error> {
        self.serialize_str(name)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<u32, Error> {
        if name != KEPT {
            return value.serialize(self);
        }
        let Self(packer) = self;
        packer.kept = true;
        let written = value.serialize(Writer(packer));
        packer.kept = false;
        written
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        value: &T,
    ) -> Result<u32, Error> {
        let mut open = self.0.open(Some(EMPTY));
        open.named(name)?;
        open.value(value)?;
        open.close()
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Open<'p, 'b>, Error> {
        Ok(self.0.open(None))
    }

    fn serialize_tuple(self, _: usize) -> Result<Open<'p, 'b>, Error> {
        Ok(self.0.open(None))
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Open<'p, 'b>, Error> {
        Ok(self.0.open(None))
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Open<'p, 'b>, Error> {
        let mut open = self.0.open(None);
        open.variant = Some(name);
        Ok(open)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Open<'p, 'b>, Error> {
        Ok(self.0.open(Some(EMPTY)))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Open<'p, 'b>, Error> {
        Ok(self.0.open(Some(EMPTY)))
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Open<'p, 'b>, Error> {
        let mut open = self.0.open(Some(EMPTY));
        open.variant = Some(name);
        Ok(open)
    }
}

impl ser::SerializeMap for Open<'_, '_> {
    type Ok = u32;
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.packer.key_of = self.shape;
        let shape = key.serialize(Writer(self.packer))?;
        // A key that is no string or number leaves it untaken.
        if self.packer.key_of.take().is_some() {
            return Err(Error::Key);
        }
        self.shape = Some(shape);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.value(value)
    }

    fn end(self) -> Result<u32, Error> {
        self.close()
    }
}

/// What adds to a list, or to an object under the key it names.
macro_rules! parts {
    ($($kind:ident::$method:ident$(($key:ident))?),*) => {
        $(impl ser::$kind for Open<'_, '_> {
            type Ok = u32;
            type Error = Error;

            fn $method<T: Serialize + ?Sized>(
                &mut self,
                $($key: &'static str,)?
                value: &T,
            ) -> Result<(), Error> {
                $(self.named($key)?;)?
                self.value(value)
            }

            fn end(self) -> Result<u32, Error> {
                self.close()
            }
        })*
    };
}

parts!(
    SerializeSeq::serialize_element,
    SerializeTuple::serialize_element,
    SerializeTupleStruct::serialize_field,
    SerializeTupleVariant::serialize_field,
    SerializeStruct::serialize_field(key),
    SerializeStructVariant::serialize_field(key)
);
