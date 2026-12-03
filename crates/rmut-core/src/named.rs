//! One list for an enum of named actions: each variant with the name
//! a config file uses for it and the line the help screen shows. The
//! enum, `name()`, `describe()` and `all()` all come from that list,
//! so a variant cannot be missing from one of them.

/// Declares the enum and its `name`, `describe` and `all`. The order
/// of the list is the order `all()` gives, which is the order a help
/// screen or a menu shows them in.
///
/// ```
/// rmut_core::named_enum! {
///     #[derive(Clone, Copy, PartialEq, Eq, Debug)]
///     pub enum Step {
///         Up => "up", "one line up";
///         /// Doc comments stay on their variant.
///         Down => "down", "one line down";
///     }
/// }
/// assert_eq!(Step::Down.name(), "down");
/// assert_eq!(Step::all(), &[Step::Up, Step::Down]);
/// ```
#[macro_export]
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident => $str:literal, $desc:literal; )*
        }
    ) => {
        $(#[$meta])*
        $vis enum $name {
            $( $(#[$vmeta])* $variant, )*
        }

        impl $name {
            /// The name a config file (`bind`, `:exec`) uses.
            pub fn name(self) -> &'static str {
                match self {
                    $( $name::$variant => $str, )*
                }
            }

            /// The line the help screen shows.
            pub fn describe(self) -> &'static str {
                match self {
                    $( $name::$variant => $desc, )*
                }
            }

            /// Every variant, in the order they are listed.
            pub fn all() -> &'static [$name] {
                &[ $( $name::$variant, )* ]
            }
        }
    };
}
