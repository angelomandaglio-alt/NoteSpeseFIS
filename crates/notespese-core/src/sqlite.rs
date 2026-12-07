//! Accesso minimo a SQLite con le funzioni C della libreria.
//!
//! Su Windows il motore SQLite è compilato dentro l'eseguibile (`libsqlite3-sys`
//! con `bundled`), su Linux si usa `libsqlite3` del sistema. Qui ci sono solo le
//! poche funzioni che servono (come in PERES): aprire, preparare, collegare i
//! parametri, leggere le righe, transazioni.

#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::ptr::null_mut;

#[repr(C)]
pub struct sqlite3 {
    _p: [u8; 0],
}
#[repr(C)]
pub struct sqlite3_stmt {
    _p: [u8; 0],
}

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_OPEN_READWRITE: c_int = 0x02;
const SQLITE_OPEN_CREATE: c_int = 0x04;
const SQLITE_OPEN_FULLMUTEX: c_int = 0x0001_0000;
const SQLITE_INTEGER: c_int = 1;
const SQLITE_FLOAT: c_int = 2;
const SQLITE_TEXT: c_int = 3;
const SQLITE_BLOB: c_int = 4;

/// `SQLITE_TRANSIENT`: SQLite si fa una copia dei dati collegati.
fn transient() -> Option<unsafe extern "C" fn(*mut c_void)> {
    // SAFETY: SQLITE_TRANSIENT è per definizione il puntatore -1.
    unsafe { std::mem::transmute::<isize, Option<unsafe extern "C" fn(*mut c_void)>>(-1) }
}

extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        db: *mut *mut sqlite3,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close_v2(db: *mut sqlite3) -> c_int;
    fn sqlite3_errmsg(db: *mut sqlite3) -> *const c_char;
    fn sqlite3_exec(
        db: *mut sqlite3,
        sql: *const c_char,
        cb: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        arg: *mut c_void,
        err: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_free(p: *mut c_void);
    fn sqlite3_busy_timeout(db: *mut sqlite3, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: *mut sqlite3,
        sql: *const c_char,
        n: c_int,
        stmt: *mut *mut sqlite3_stmt,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut sqlite3_stmt) -> c_int;
    fn sqlite3_finalize(stmt: *mut sqlite3_stmt) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut sqlite3_stmt, i: c_int, v: i64) -> c_int;
    fn sqlite3_bind_double(stmt: *mut sqlite3_stmt, i: c_int, v: f64) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut sqlite3_stmt,
        i: c_int,
        v: *const c_char,
        n: c_int,
        d: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_bind_blob(
        stmt: *mut sqlite3_stmt,
        i: c_int,
        v: *const c_void,
        n: c_int,
        d: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    fn sqlite3_bind_null(stmt: *mut sqlite3_stmt, i: c_int) -> c_int;
    fn sqlite3_column_count(stmt: *mut sqlite3_stmt) -> c_int;
    fn sqlite3_column_type(stmt: *mut sqlite3_stmt, i: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut sqlite3_stmt, i: c_int) -> i64;
    fn sqlite3_column_double(stmt: *mut sqlite3_stmt, i: c_int) -> f64;
    fn sqlite3_column_text(stmt: *mut sqlite3_stmt, i: c_int) -> *const u8;
    fn sqlite3_column_blob(stmt: *mut sqlite3_stmt, i: c_int) -> *const c_void;
    fn sqlite3_column_bytes(stmt: *mut sqlite3_stmt, i: c_int) -> c_int;
    fn sqlite3_changes(db: *mut sqlite3) -> c_int;
    fn sqlite3_last_insert_rowid(db: *mut sqlite3) -> i64;
    fn sqlite3_get_autocommit(db: *mut sqlite3) -> c_int;
}

/// Valore di una colonna o di un parametro.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn as_i64(&self) -> i64 {
        match self {
            Value::Int(i) => *i,
            Value::Real(f) => *f as i64,
            Value::Text(t) => t.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }
    pub fn as_f64(&self) -> f64 {
        match self {
            Value::Int(i) => *i as f64,
            Value::Real(f) => *f,
            Value::Text(t) => t.trim().replace(',', ".").parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    pub fn as_opt_i64(&self) -> Option<i64> {
        match self {
            Value::Null => None,
            v => Some(v.as_i64()),
        }
    }
    pub fn as_string(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Real(f) => f.to_string(),
            Value::Text(t) => t.clone(),
            Value::Blob(b) => String::from_utf8_lossy(b).into_owned(),
        }
    }
    pub fn as_bool(&self) -> bool {
        self.as_i64() != 0
    }
    pub fn into_blob(self) -> Option<Vec<u8>> {
        match self {
            Value::Blob(b) if !b.is_empty() => Some(b),
            _ => None,
        }
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}
impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Int(v as i64)
    }
}
impl From<u32> for Value {
    fn from(v: u32) -> Self {
        Value::Int(v as i64)
    }
}
impl From<usize> for Value {
    fn from(v: usize) -> Self {
        Value::Int(v as i64)
    }
}
impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Int(v as i64)
    }
}
impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Real(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Text(v.to_string())
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Text(v)
    }
}
impl From<&String> for Value {
    fn from(v: &String) -> Self {
        Value::Text(v.clone())
    }
}
impl From<Option<i64>> for Value {
    fn from(v: Option<i64>) -> Self {
        v.map(Value::Int).unwrap_or(Value::Null)
    }
}
impl From<&Option<Vec<u8>>> for Value {
    fn from(v: &Option<Vec<u8>>) -> Self {
        match v {
            Some(b) => Value::Blob(b.clone()),
            None => Value::Null,
        }
    }
}
impl From<&[u8]> for Value {
    fn from(v: &[u8]) -> Self {
        Value::Blob(v.to_vec())
    }
}

/// Una riga di risultato.
pub type Row = Vec<Value>;

/// Collegamento a un database SQLite.
pub struct Db {
    raw: *mut sqlite3,
}

// SQLite è aperto in modalità "serialized" (FULLMUTEX): si può passare tra thread.
unsafe impl Send for Db {}

impl Db {
    /// Apre (o crea) il file del database.
    pub fn open(path: &Path) -> Result<Db, String> {
        let name = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let mut raw = null_mut();
        let rc = unsafe {
            sqlite3_open_v2(
                name.as_ptr(),
                &mut raw,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX,
                std::ptr::null(),
            )
        };
        let db = Db { raw };
        if rc != SQLITE_OK {
            return Err(db.error());
        }
        unsafe { sqlite3_busy_timeout(raw, 8000) };
        Ok(db)
    }

    /// Database in memoria (prove).
    pub fn memory() -> Result<Db, String> {
        Db::open(Path::new(":memory:"))
    }

    fn error(&self) -> String {
        if self.raw.is_null() {
            return "SQLite: memoria esaurita".into();
        }
        unsafe { CStr::from_ptr(sqlite3_errmsg(self.raw)) }
            .to_string_lossy()
            .into_owned()
    }

    /// Esegue uno o più comandi SQL senza parametri.
    pub fn batch(&self, sql: &str) -> Result<(), String> {
        let c = CString::new(sql).map_err(|e| e.to_string())?;
        let mut err: *mut c_char = null_mut();
        let rc = unsafe { sqlite3_exec(self.raw, c.as_ptr(), None, null_mut(), &mut err) };
        if rc != SQLITE_OK {
            let msg = if err.is_null() {
                self.error()
            } else {
                let m = unsafe { CStr::from_ptr(err) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { sqlite3_free(err as *mut c_void) };
                m
            };
            return Err(msg);
        }
        Ok(())
    }

    fn prepare(&self, sql: &str, params: &[Value]) -> Result<Stmt<'_>, String> {
        let c = CString::new(sql).map_err(|e| e.to_string())?;
        let mut raw = null_mut();
        let rc = unsafe { sqlite3_prepare_v2(self.raw, c.as_ptr(), -1, &mut raw, null_mut()) };
        if rc != SQLITE_OK {
            return Err(format!("{} [{sql}]", self.error()));
        }
        let st = Stmt { db: self, raw };
        for (i, p) in params.iter().enumerate() {
            let i = i as c_int + 1;
            let rc = unsafe {
                match p {
                    Value::Null => sqlite3_bind_null(raw, i),
                    Value::Int(v) => sqlite3_bind_int64(raw, i, *v),
                    Value::Real(v) => sqlite3_bind_double(raw, i, *v),
                    Value::Text(t) => sqlite3_bind_text(
                        raw,
                        i,
                        t.as_ptr() as *const c_char,
                        t.len() as c_int,
                        transient(),
                    ),
                    Value::Blob(b) => sqlite3_bind_blob(
                        raw,
                        i,
                        b.as_ptr() as *const c_void,
                        b.len() as c_int,
                        transient(),
                    ),
                }
            };
            if rc != SQLITE_OK {
                return Err(self.error());
            }
        }
        Ok(st)
    }

    /// Esegue un comando con parametri `?1, ?2…`; restituisce le righe toccate.
    pub fn exec(&self, sql: &str, params: &[Value]) -> Result<usize, String> {
        let st = self.prepare(sql, params)?;
        loop {
            match unsafe { sqlite3_step(st.raw) } {
                SQLITE_ROW => continue,
                SQLITE_DONE => break,
                _ => return Err(format!("{} [{sql}]", self.error())),
            }
        }
        Ok(unsafe { sqlite3_changes(self.raw) } as usize)
    }

    /// Inserisce e restituisce l'id della nuova riga.
    pub fn insert(&self, sql: &str, params: &[Value]) -> Result<i64, String> {
        self.exec(sql, params)?;
        Ok(unsafe { sqlite3_last_insert_rowid(self.raw) })
    }

    /// Esegue una query e restituisce tutte le righe.
    pub fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, String> {
        let st = self.prepare(sql, params)?;
        let mut rows = Vec::new();
        let cols = unsafe { sqlite3_column_count(st.raw) };
        loop {
            match unsafe { sqlite3_step(st.raw) } {
                SQLITE_ROW => {
                    let mut row = Vec::with_capacity(cols as usize);
                    for c in 0..cols {
                        row.push(st.column(c));
                    }
                    rows.push(row);
                }
                SQLITE_DONE => break,
                _ => return Err(format!("{} [{sql}]", self.error())),
            }
        }
        Ok(rows)
    }

    /// Prima riga (se c'è).
    pub fn query_row(&self, sql: &str, params: &[Value]) -> Result<Option<Row>, String> {
        Ok(self.query(sql, params)?.into_iter().next())
    }

    /// Primo valore della prima riga.
    pub fn value(&self, sql: &str, params: &[Value]) -> Result<Value, String> {
        Ok(self
            .query_row(sql, params)?
            .and_then(|r| r.into_iter().next())
            .unwrap_or(Value::Null))
    }

    /// Esegue `f` in una transazione: se `f` fallisce si annulla tutto.
    pub fn transaction<T>(&self, f: impl FnOnce(&Db) -> Result<T, String>) -> Result<T, String> {
        // dentro un'altra transazione (es. rinominare una tipologia mentre si
        // salvano tutte): un savepoint, che va e viene con la transazione esterna
        if unsafe { sqlite3_get_autocommit(self.raw) } == 0 {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let sp = format!("sp{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            self.batch(&format!("SAVEPOINT {sp}"))?;
            return match f(self) {
                Ok(v) => {
                    self.batch(&format!("RELEASE {sp}"))?;
                    Ok(v)
                }
                Err(e) => {
                    let _ = self.batch(&format!("ROLLBACK TO {sp}; RELEASE {sp}"));
                    Err(e)
                }
            };
        }
        self.batch("BEGIN IMMEDIATE")?;
        match f(self) {
            Ok(v) => {
                self.batch("COMMIT")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.batch("ROLLBACK");
                Err(e)
            }
        }
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { sqlite3_close_v2(self.raw) };
        }
    }
}

struct Stmt<'a> {
    #[allow(dead_code)]
    db: &'a Db,
    raw: *mut sqlite3_stmt,
}

impl Stmt<'_> {
    fn column(&self, c: c_int) -> Value {
        unsafe {
            match sqlite3_column_type(self.raw, c) {
                SQLITE_INTEGER => Value::Int(sqlite3_column_int64(self.raw, c)),
                SQLITE_FLOAT => Value::Real(sqlite3_column_double(self.raw, c)),
                SQLITE_TEXT => {
                    let p = sqlite3_column_text(self.raw, c);
                    let n = sqlite3_column_bytes(self.raw, c) as usize;
                    if p.is_null() {
                        Value::Text(String::new())
                    } else {
                        Value::Text(
                            String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned(),
                        )
                    }
                }
                SQLITE_BLOB => {
                    let p = sqlite3_column_blob(self.raw, c) as *const u8;
                    let n = sqlite3_column_bytes(self.raw, c) as usize;
                    if p.is_null() || n == 0 {
                        Value::Blob(Vec::new())
                    } else {
                        Value::Blob(std::slice::from_raw_parts(p, n).to_vec())
                    }
                }
                _ => Value::Null,
            }
        }
    }
}

impl Drop for Stmt<'_> {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.raw) };
    }
}

/// Parametri di una query: `params![a, b, c]`.
#[macro_export]
macro_rules! params {
    ($($v:expr),* $(,)?) => {
        &[$($crate::sqlite::Value::from($v)),*][..]
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transazioni_annidate() {
        let db = Db::memory().unwrap();
        db.batch("CREATE TABLE t(a INTEGER)").unwrap();
        // una transazione dentro l'altra: si salva tutto insieme
        db.transaction(|d| {
            d.exec("INSERT INTO t(a) VALUES(1)", &[])?;
            d.transaction(|d| d.exec("INSERT INTO t(a) VALUES(2)", &[]))?;
            Ok(())
        })
        .unwrap();
        assert_eq!(db.value("SELECT COUNT(*) FROM t", &[]).unwrap().as_i64(), 2);
        // l'interna fallisce: si annulla solo lei, l'esterna va avanti
        db.transaction(|d| {
            d.exec("INSERT INTO t(a) VALUES(3)", &[])?;
            let _ = d.transaction(|d| {
                d.exec("INSERT INTO t(a) VALUES(4)", &[])?;
                Err::<(), _>("no".to_string())
            });
            Ok(())
        })
        .unwrap();
        assert_eq!(db.value("SELECT COUNT(*) FROM t", &[]).unwrap().as_i64(), 3);
        // l'esterna fallisce: si annulla tutto, anche l'interna
        let _ = db.transaction(|d| {
            d.transaction(|d| d.exec("INSERT INTO t(a) VALUES(5)", &[]))?;
            Err::<(), _>("no".to_string())
        });
        assert_eq!(db.value("SELECT COUNT(*) FROM t", &[]).unwrap().as_i64(), 3);
    }

    #[test]
    fn basic() {
        let db = Db::memory().unwrap();
        db.batch("CREATE TABLE t(id INTEGER PRIMARY KEY, a TEXT, b REAL, c BLOB)")
            .unwrap();
        let id = db
            .insert(
                "INSERT INTO t(a,b,c) VALUES(?1,?2,?3)",
                params!["città ©", 1.5, &b"\x00\x01"[..]],
            )
            .unwrap();
        assert_eq!(id, 1);
        let r = db
            .query("SELECT a,b,c FROM t WHERE id=?1", params![id])
            .unwrap();
        assert_eq!(r[0][0], Value::Text("città ©".into()));
        assert_eq!(r[0][1].as_f64(), 1.5);
        assert_eq!(r[0][2], Value::Blob(vec![0, 1]));
        let e = db.transaction(|d| {
            d.exec("INSERT INTO t(a) VALUES('x')", &[])?;
            Err::<(), _>("annulla".to_string())
        });
        assert!(e.is_err());
        assert_eq!(db.value("SELECT COUNT(*) FROM t", &[]).unwrap().as_i64(), 1);
    }
}
