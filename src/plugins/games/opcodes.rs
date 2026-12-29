// The lookup type is separate from the constant type so a borrowed &str can
// match a static tag. WotLK has mixed-width IDs and its own login/world lookup.
macro_rules! opcodes {
    // Protocols with terse tags can use each constant's doc comment as its
    // short explanation in the packet inspector.
    (
        pub struct $name:ident($index:ty) {
            $(
                #[doc = $meaning:literal]
                pub const $id:ident: $ty:ty = $value:literal;
            )+
        }
    ) => {
        opcodes! {
            @table pub struct $name($index) {
                $(#[doc = $meaning] pub const $id: $ty = $value;)+
            }
        }

        impl $name {
            fn meaning(opcode: $index) -> Option<&'static str> {
                match opcode {
                    $(Self::$id => Some($meaning.trim()),)+
                    _ => None,
                }
            }
        }
    };

    (pub struct $name:ident($index:ty) { $($entries:tt)* }) => {
        opcodes! { @table pub struct $name($index) { $($entries)* } }
    };

    (
        @table pub struct $name:ident($index:ty) {
            $(
                $(#[$attr:meta])*
                pub const $id:ident: $ty:ty = $value:literal;
            )+
        }
    ) => {
        pub struct $name;

        impl $name {
            $(
                $(#[$attr])*
                pub const $id: $ty = $value;
            )+

            pub const ALL: &'static [$index] = &[$(Self::$id),+];

            pub fn get_opcode_name(opcode: $index) -> Option<&'static str> {
                match opcode {
                    $(Self::$id => Some(stringify!($id)),)+
                    _ => None,
                }
            }
        }
    };
}

pub(super) use opcodes;
