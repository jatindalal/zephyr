use std::fmt;

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    NotFound(String),
    Conflict(String),
    InvalidInput(String),
    UnsupportedSchema(i64),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(error) => write!(f, "database error: {error}"),
            Error::NotFound(id) => write!(f, "not found: {id}"),
            Error::Conflict(message) | Error::InvalidInput(message) => write!(f, "{message}"),
            Error::UnsupportedSchema(version) => {
                write!(
                    f,
                    "database schema version {version} is newer than supported"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Error::Sqlite(error)
    }
}
