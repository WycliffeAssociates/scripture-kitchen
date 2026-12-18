//! The only SQL tiffin needs from a driver: run a script, run a statement,
//! read rows. rusqlite is the native driver.

#[cfg(feature = "sqlite")]
use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

#[cfg(feature = "sqlite")]
impl Value {
    pub(crate) fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn into_blob(self) -> Option<Vec<u8>> {
        match self {
            Value::Blob(bytes) => Some(bytes),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.to_owned())
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Int(n)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Value {
        value.map_or(Value::Null, Into::into)
    }
}

#[cfg(feature = "sqlite")]
pub(crate) trait Driver {
    fn script(&self, sql: &str) -> Result<(), Error>;
    fn run(&self, sql: &str, params: &[Value]) -> Result<(), Error>;
    fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error>;
    /// Refuses a statement that writes.
    fn select(&self, sql: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), Error>;
}

#[cfg(feature = "sqlite")]
impl Driver for rusqlite::Connection {
    fn script(&self, sql: &str) -> Result<(), Error> {
        self.execute_batch(sql).map_err(sql_error)
    }

    fn run(&self, sql: &str, params: &[Value]) -> Result<(), Error> {
        self.prepare_cached(sql)
            .and_then(|mut statement| {
                statement.execute(rusqlite::params_from_iter(params.iter().map(Value::as_sql)))
            })
            .map(drop)
            .map_err(sql_error)
    }

    fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let mut statement = self.prepare_cached(sql).map_err(sql_error)?;
        collect(&mut statement, params)
    }

    fn select(&self, sql: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), Error> {
        let mut statement = self.prepare(sql).map_err(sql_error)?;
        if !statement.readonly() {
            return Err(Error::Sql("only a statement that reads is run".into()));
        }
        let columns = (0..statement.column_count())
            .map(|at| statement.column_name(at).map(String::from))
            .collect::<Result<_, _>>()
            .map_err(sql_error)?;
        Ok((columns, collect(&mut statement, &[])?))
    }
}

#[cfg(feature = "sqlite")]
fn collect(
    statement: &mut rusqlite::Statement<'_>,
    params: &[Value],
) -> Result<Vec<Vec<Value>>, Error> {
    let width = statement.column_count();
    let mut rows = statement
        .query(rusqlite::params_from_iter(params.iter().map(Value::as_sql)))
        .map_err(sql_error)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(sql_error)? {
        let mut values = Vec::with_capacity(width);
        for column in 0..width {
            use rusqlite::types::ValueRef;
            values.push(match row.get_ref(column).map_err(sql_error)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => Value::Int(n),
                ValueRef::Real(x) => Value::Real(x),
                ValueRef::Text(text) => Value::Text(String::from_utf8_lossy(text).into_owned()),
                ValueRef::Blob(bytes) => Value::Blob(bytes.to_vec()),
            });
        }
        out.push(values);
    }
    Ok(out)
}

#[cfg(feature = "sqlite")]
impl Value {
    /// A parameter through the `ToSql` impls rusqlite has kept from 0.32 to 0.44.
    fn as_sql(&self) -> &dyn rusqlite::ToSql {
        match self {
            Value::Null => &rusqlite::types::Null,
            Value::Int(n) => n,
            Value::Real(x) => x,
            Value::Text(text) => text,
            Value::Blob(bytes) => bytes,
        }
    }
}

#[cfg(feature = "sqlite")]
fn sql_error(error: rusqlite::Error) -> Error {
    Error::Sql(error.to_string())
}
