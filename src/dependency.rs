use smol_str::SmolStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Mode {
    Required,
    Optional,
}

impl Mode {
    pub const fn is_required(&self) -> bool {
        matches!(self, Self::Required)
    }
    pub const fn is_optional(&self) -> bool {
        matches!(self, Self::Optional)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dependency {
    name: SmolStr,
    mode: Mode,
}

impl Dependency {
    pub fn required(name: impl Into<SmolStr>) -> Self {
        Self {
            name: name.into(),
            mode: Mode::Required,
        }
    }

    pub fn optional(name: impl Into<SmolStr>) -> Self {
        Self {
            name: name.into(),
            mode: Mode::Optional,
        }
    }

    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    #[inline]
    pub const fn is_required(&self) -> bool {
        self.mode.is_required()
    }

    #[inline]
    pub const fn is_optional(&self) -> bool {
        self.mode.is_optional()
    }
}
