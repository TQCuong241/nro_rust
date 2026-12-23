use crate::DataError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CatalogValue {
    Null,
    Text(String),
}

impl CatalogValue {
    fn text(&self) -> Option<&str> {
        match self {
            Self::Null => None,
            Self::Text(value) => Some(value),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CatalogRecord {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CatalogValue>>,
}

impl CatalogRecord {
    pub fn text<'a>(&self, row: &'a [CatalogValue], column: &str) -> Result<&'a str, DataError> {
        let index = self.column_index(column)?;
        row.get(index)
            .and_then(CatalogValue::text)
            .ok_or_else(|| DataError::InvalidValue {
                table: self.table.clone(),
                column: column.to_owned(),
                value: "NULL".to_owned(),
            })
    }

    pub fn i8(&self, row: &[CatalogValue], column: &str) -> Result<i8, DataError> {
        self.number(row, column)
    }

    pub fn i16(&self, row: &[CatalogValue], column: &str) -> Result<i16, DataError> {
        self.number(row, column)
    }

    pub fn i32(&self, row: &[CatalogValue], column: &str) -> Result<i32, DataError> {
        self.number(row, column)
    }

    pub fn i64(&self, row: &[CatalogValue], column: &str) -> Result<i64, DataError> {
        self.number(row, column)
    }

    fn number<T>(&self, row: &[CatalogValue], column: &str) -> Result<T, DataError>
    where
        T: std::str::FromStr,
    {
        let value = self.text(row, column)?;
        value.parse().map_err(|_| DataError::InvalidValue {
            table: self.table.clone(),
            column: column.to_owned(),
            value: value.to_owned(),
        })
    }

    fn column_index(&self, column: &str) -> Result<usize, DataError> {
        self.columns
            .iter()
            .position(|candidate| candidate.eq_ignore_ascii_case(column))
            .ok_or_else(|| DataError::MissingColumn {
                table: self.table.clone(),
                column: column.to_owned(),
            })
    }
}
