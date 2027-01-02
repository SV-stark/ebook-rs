use std::fmt;

/// Convenience `Result` type alias for `ebook-rs` operations.
pub type Result<T> = std::result::Result<T, EbookError>;

/// Strongly-typed error enum for `ebook-rs` operations and multi-format parsers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum EbookError {
    /// File or stream input/output error.
    Io(String),
    /// XML or HTML structural parsing error.
    Xml(String),
    /// Zip or container archive extraction error.
    Zip(String),
    /// Digital Rights Management (DRM / ADEPT / LCP / Mobipocket) restriction.
    DrmProtected(String),
    /// Unsupported or invalid eBook format specifications.
    InvalidFormat(String),
    /// Data integrity or corrupted file record.
    CorruptedData(String),
    /// Missing file, entry, or resource within an eBook archive.
    NotFound(String),
    /// A Cargo feature required for this format or operation is not enabled.
    FeatureDisabled {
        feature: &'static str,
        message: String,
    },
    /// A detected format is intentionally unsupported (with a user-facing hint).
    UnsupportedFormat { format: String, hint: String },
    /// General or custom operation error message.
    Custom(String),
}

impl EbookError {
    /// Returns the underlying human-readable error message.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            EbookError::Io(msg)
            | EbookError::Xml(msg)
            | EbookError::Zip(msg)
            | EbookError::DrmProtected(msg)
            | EbookError::InvalidFormat(msg)
            | EbookError::CorruptedData(msg)
            | EbookError::NotFound(msg)
            | EbookError::FeatureDisabled { message: msg, .. }
            | EbookError::UnsupportedFormat { hint: msg, .. }
            | EbookError::Custom(msg) => msg,
        }
    }

    /// Returns `true` if this is an [`EbookError::FeatureDisabled`] variant.
    #[must_use]
    pub const fn is_feature_disabled(&self) -> bool {
        matches!(self, EbookError::FeatureDisabled { .. })
    }

    /// Returns `true` if this is an [`EbookError::UnsupportedFormat`] variant.
    #[must_use]
    pub const fn is_unsupported_format(&self) -> bool {
        matches!(self, EbookError::UnsupportedFormat { .. })
    }

    /// Returns `true` if this is an [`EbookError::Io`] variant.
    #[must_use]
    pub const fn is_io(&self) -> bool {
        matches!(self, EbookError::Io(_))
    }

    /// Returns `true` if this is an [`EbookError::DrmProtected`] variant.
    #[must_use]
    pub const fn is_drm(&self) -> bool {
        matches!(self, EbookError::DrmProtected(_))
    }

    /// Returns `true` if this is an [`EbookError::NotFound`] variant.
    #[must_use]
    pub const fn is_not_found(&self) -> bool {
        matches!(self, EbookError::NotFound(_))
    }

    /// Returns `true` if this is an [`EbookError::InvalidFormat`] variant.
    #[must_use]
    pub const fn is_invalid_format(&self) -> bool {
        matches!(self, EbookError::InvalidFormat(_))
    }

    /// Returns `true` if this is an [`EbookError::CorruptedData`] variant.
    #[must_use]
    pub const fn is_corrupted(&self) -> bool {
        matches!(self, EbookError::CorruptedData(_))
    }
}

impl fmt::Display for EbookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EbookError::Io(msg) => write!(f, "i/o error: {msg}"),
            EbookError::Xml(msg) => write!(f, "xml parse error: {msg}"),
            EbookError::Zip(msg) => write!(f, "zip archive error: {msg}"),
            EbookError::DrmProtected(msg) => write!(f, "drm protected: {msg}"),
            EbookError::InvalidFormat(msg) => write!(f, "invalid format: {msg}"),
            EbookError::CorruptedData(msg) => write!(f, "corrupted data: {msg}"),
            EbookError::NotFound(msg) => write!(f, "not found: {msg}"),
            EbookError::FeatureDisabled { message, .. } => write!(f, "{message}"),
            EbookError::UnsupportedFormat { hint, .. } => write!(f, "{hint}"),
            EbookError::Custom(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for EbookError {}

impl From<std::io::Error> for EbookError {
    fn from(err: std::io::Error) -> Self {
        EbookError::Io(err.to_string())
    }
}

impl From<String> for EbookError {
    fn from(msg: String) -> Self {
        EbookError::Custom(msg)
    }
}

impl From<&str> for EbookError {
    fn from(msg: &str) -> Self {
        EbookError::Custom(msg.to_string())
    }
}

impl From<EbookError> for String {
    fn from(err: EbookError) -> Self {
        err.to_string()
    }
}
