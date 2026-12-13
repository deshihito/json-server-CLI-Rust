use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::adapters_normalized_adapter::{data_for_write, normalize_data};
use crate::service::{Data, IdMode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileFormat {
    Json,
    Json5,
}

#[derive(Clone, Debug)]
pub struct Store {
    pub data: Data,
    path: Option<PathBuf>,
    format: FileFormat,
    id_mode: IdMode,
}

impl Store {
    pub fn memory(data: Data, id_mode: IdMode) -> Self {
        Self {
            data,
            path: None,
            format: FileFormat::Json,
            id_mode,
        }
    }

    pub fn load(path: impl AsRef<Path>, id_mode: IdMode) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let format = if path.extension().and_then(|ext| ext.to_str()) == Some("json5") {
            FileFormat::Json5
        } else {
            FileFormat::Json
        };
        let data = read_data_file(&path, format, id_mode)?;
        Ok(Self {
            data,
            path: Some(path),
            format,
            id_mode,
        })
    }

    pub fn reload(&mut self) -> io::Result<bool> {
        let Some(path) = &self.path else {
            return Ok(false);
        };
        let data = read_data_file(path, self.format, self.id_mode)?;
        if data == self.data {
            return Ok(false);
        }
        self.data = data;
        Ok(true)
    }

    pub fn persist(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let data = data_for_write(&self.data, self.id_mode);
        let serialized = serde_json::to_string_pretty(&Value::Object(data))
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_atomic(path, serialized.as_bytes())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn id_mode(&self) -> IdMode {
        self.id_mode
    }
}

pub fn parse_data(contents: &str, format: FileFormat, id_mode: IdMode) -> Result<Data, String> {
    let value = match format {
        FileFormat::Json => {
            serde_json::from_str::<Value>(contents).map_err(|error| error.to_string())?
        }
        FileFormat::Json5 => {
            json5::from_str::<Value>(contents).map_err(|error| error.to_string())?
        }
    };
    let Value::Object(mut object) = value else {
        return Err("Data must be an object".to_string());
    };
    validate_data(&object)?;
    Ok(normalize_data(&mut object, id_mode))
}

pub fn validate_data(data: &Data) -> Result<(), String> {
    for (key, value) in data {
        if key == "$schema" {
            continue;
        }
        if key.contains('/') {
            return Err(format!(
                "Oops, found / character in database property '{}'. / aren't supported",
                key
            ));
        }
        if !(value.is_array() || value.is_object()) {
            return Err(format!(
                "Type of \"{}\" ({}) is not supported. Use objects or arrays of objects.",
                key,
                match value {
                    Value::Null => "null",
                    Value::Bool(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    Value::Array(_) | Value::Object(_) => unreachable!(),
                }
            ));
        }
    }
    Ok(())
}

fn read_data_file(path: &Path, format: FileFormat, id_mode: IdMode) -> io::Result<Data> {
    let contents = fs::read_to_string(path)?;
    parse_data(&contents, format, id_mode)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("db.json");
    let temp_path = parent.join(format!(
        ".{}.json-server-{}.tmp",
        file_name,
        std::process::id()
    ));

    fs::write(&temp_path, bytes)?;
    match fs::rename(&temp_path, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp_path);
            Err(error)
        }
    }
}
