//! Finds the numbers no file can hold: JSON has no NaN and no infinity, both are written as `null`, which no number
//! field reads.

use serde::ser::{self, Serialize};
use std::fmt::{self, Display, Write};

/// The path of the first number in `value` that is not finite (`pages[1].symbols[0].pos.x`), as the fields are written.
pub fn first_not_finite<T: Serialize + ?Sized>(value: &T) -> Option<String> {
    let mut look = Look { path: Vec::new(), found: Vec::new(), all: false };
    _ = value.serialize(&mut look);
    look.found.pop()
}

/// The path of a number that is not finite in `after` and was not in `before`: `None` when each of them stood in such a
/// field before, at whatever place of its lists, so that what holds one already can still be changed.
pub fn first_brought<T: Serialize + ?Sized>(before: Option<&T>, after: &T) -> Option<String> {
    let first = first_not_finite(after)?;
    let Some(before) = before else { return Some(first) };
    let all = |value: &T| {
        let mut look = Look { path: Vec::new(), found: Vec::new(), all: true };
        _ = value.serialize(&mut look);
        look.found
    };
    let mut had = all(before).iter().map(|path| field_of(path)).collect::<Vec<_>>();
    all(after).into_iter().find(|path| {
        let field = field_of(path);
        had.iter().position(|had| *had == field).map(|i| had.swap_remove(i)).is_none()
    })
}

/// `path` without the places in its lists.
fn field_of(path: &str) -> String {
    let mut inside = false;
    path.chars().filter(|c| {
        inside = *c == '[' || inside && *c != ']';
        !inside
    }).collect()
}

enum Step {
    Field(&'static str),
    Key(String),
    Index(usize),
}

/// Goes over a value and notes the first number that is not finite, or `all`; `path` leads to where it is.
struct Look {
    path: Vec<Step>,
    found: Vec<String>,
    all: bool,
}

impl Look {
    fn number(&mut self, finite: bool) -> Result<(), Stop> {
        if finite {
            return Ok(());
        }
        self.found.push(self.text());
        if self.all { Ok(()) } else { Err(Stop::Found) }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for step in &self.path {
            let dot = if out.is_empty() { "" } else { "." };
            let _ = match step {
                Step::Field(name) => write!(out, "{dot}{name}"),
                Step::Key(name) => write!(out, "{dot}{name}"),
                Step::Index(i) => write!(out, "[{i}]"),
            };
        }
        out
    }

    fn at<T: Serialize + ?Sized>(&mut self, step: Step, value: &T) -> Result<(), Stop> {
        self.path.push(step);
        value.serialize(&mut *self)?;
        self.path.pop();
        Ok(())
    }
}

#[derive(Debug)]
enum Stop {
    Found,
    /// The value itself cannot be written: told by the writer.
    Other,
}

impl Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::Found => "a number that is not finite",
            Stop::Other => "a value that cannot be written",
        })
    }
}

impl std::error::Error for Stop {}

impl ser::Error for Stop {
    fn custom<T: Display>(_: T) -> Stop {
        Stop::Other
    }
}

macro_rules! nothing {
    ($($name:ident: $ty:ty),*) => { $(fn $name(self, _: $ty) -> Result<(), Stop> { Ok(()) })* };
}

impl<'a> ser::Serializer for &'a mut Look {
    type Ok = ();
    type Error = Stop;
    type SerializeSeq = Items<'a>;
    type SerializeTuple = Items<'a>;
    type SerializeTupleStruct = Items<'a>;
    type SerializeTupleVariant = Items<'a>;
    type SerializeMap = Items<'a>;
    type SerializeStruct = Items<'a>;
    type SerializeStructVariant = Items<'a>;

    nothing!(serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32, serialize_i64: i64, serialize_u8: u8,
        serialize_u16: u16, serialize_u32: u32, serialize_u64: u64, serialize_char: char, serialize_str: &str, serialize_bytes: &[u8],
        serialize_unit_struct: &'static str);

    fn serialize_f32(self, v: f32) -> Result<(), Stop> {
        self.number(v.is_finite())
    }

    fn serialize_f64(self, v: f64) -> Result<(), Stop> {
        self.number(v.is_finite())
    }

    fn serialize_none(self) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Stop> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> Result<(), Stop> {
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result<(), Stop> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, _: u32, variant: &'static str, value: &T) -> Result<(), Stop> {
        self.at(Step::Field(variant), value)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple(self, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_tuple_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of_variant(self, variant))
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of(self))
    }

    fn serialize_struct_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Items<'a>, Stop> {
        Ok(Items::of_variant(self, variant))
    }
}

/// The items of an open list, map or struct.
struct Items<'a> {
    look: &'a mut Look,
    next: usize,
    key: String,
    variant: bool,
}

impl<'a> Items<'a> {
    fn of(look: &'a mut Look) -> Items<'a> {
        Items { look, next: 0, key: String::new(), variant: false }
    }

    fn of_variant(look: &'a mut Look, variant: &'static str) -> Items<'a> {
        look.path.push(Step::Field(variant));
        Items { look, next: 0, key: String::new(), variant: true }
    }

    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        self.next += 1;
        self.look.at(Step::Index(self.next - 1), value)
    }

    fn close(self) -> Result<(), Stop> {
        if self.variant {
            self.look.path.pop();
        }
        Ok(())
    }
}

macro_rules! lists {
    ($($kind:ident $add:ident),*) => { $(
        impl ser::$kind for Items<'_> {
            type Ok = ();
            type Error = Stop;

            fn $add<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
                self.item(value)
            }

            fn end(self) -> Result<(), Stop> {
                self.close()
            }
        }
    )* };
}

lists!(SerializeSeq serialize_element, SerializeTuple serialize_element, SerializeTupleStruct serialize_field, SerializeTupleVariant serialize_field);

macro_rules! structs {
    ($($kind:ident),*) => { $(
        impl ser::$kind for Items<'_> {
            type Ok = ();
            type Error = Stop;

            fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, value: &T) -> Result<(), Stop> {
                self.look.at(Step::Field(name), value)
            }

            fn end(self) -> Result<(), Stop> {
                self.close()
            }
        }
    )* };
}

structs!(SerializeStruct, SerializeStructVariant);

impl ser::SerializeMap for Items<'_> {
    type Ok = ();
    type Error = Stop;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Stop> {
        self.key = match serde_json::to_value(key) {
            Ok(serde_json::Value::String(s)) => s,
            Ok(v) => v.to_string(),
            Err(_) => return Err(Stop::Other),
        };
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Stop> {
        let key = std::mem::take(&mut self.key);
        self.look.at(Step::Key(key), value)
    }

    fn end(self) -> Result<(), Stop> {
        self.close()
    }
}

#[cfg(test)]
mod tests;
