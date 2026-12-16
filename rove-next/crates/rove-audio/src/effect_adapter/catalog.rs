//! Shared control metadata; the manifest is the source of truth.
#[derive(Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
}

const fn spec(
    id: &'static str,
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> Spec {
    Spec {
        id,
        name,
        min,
        max,
        default,
        unit,
    }
}

macro_rules! define_effects {
    ($($variant:ident, $id:literal, $name:literal, [$($spec:expr),+ $(,)?];)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Effect {
            $($variant,)+
        }

        impl Effect {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            pub const fn id(self) -> &'static str {
                match self { $(Self::$variant => $id,)+ }
            }

            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)+ }
            }

            pub const fn specs(self) -> &'static [Spec] {
                match self {
                    $(Self::$variant => {
                        const SPECS: &[Spec] = &[$($spec,)+];
                        SPECS
                    },)+
                }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|effect| effect.id() == id)
            }
        }
    };
}

include!("catalog_generated.rs");
