/*
 * XRef Code — Versioned binary analysis queries
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

mod agentic_types;
mod arm64;
mod callers;
mod card_types;
mod context;
mod extra_ops;
mod field_search;
mod field_types;
mod formats;
mod investigate;
mod operations;
mod paging;
mod render;
mod reports;
mod row_types;
mod symbolize;
pub mod triage;
pub mod types;
pub use context::FunctionFlow;

use crate::image::Image;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::{
    io::{Read, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use types::{ApiError, Data, FunctionInfo, ImageIdentity, Pagination, Query, Response};

pub const MAX_IMAGE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 65536;
const MAX_FUNCTION_BYTES: u64 = 32768;

#[derive(Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn flag(&self) -> &AtomicBool {
        &self.0
    }
    pub fn checkpoint(&self) -> Result<(), ApiError> {
        if self.0.load(Ordering::Relaxed) { Err(ApiError::new("cancelled", "query cancelled")) } else { Ok(()) }
    }
}

pub struct Analysis {
    image: Image,
    identity: ImageIdentity,
    base: u64,
    /// SHA-256 of `image.data`, computed once for `field` searches; `image` never changes here.
    field_digest: std::sync::Mutex<Option<[u8; 32]>>,
}

impl ApiError {
    pub fn new(code: &'static str, message: impl AsRef<str>) -> Self {
        Self { code, message: clipped(message.as_ref(), 512).0 }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for ApiError {}

pub fn clipped(text: &str, limit: usize) -> (String, bool) {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), end < text.len())
}

impl Response {
    fn success(
        operation: &str,
        confidence: types::Confidence,
        image: ImageIdentity,
        data: Data,
        page: Option<Pagination>,
        warnings: Vec<&'static str>,
    ) -> Self {
        let evidence_id = triage::compute_evidence_id(&image.sha256, operation, &data);
        Self {
            schema_version: 1,
            tool: "xref",
            tool_version: env!("CARGO_PKG_VERSION"),
            build_revision: option_env!("XREF_BUILD_COMMIT"),
            image: Some(image),
            operation: operation.to_owned(),
            confidence: Some(confidence),
            evidence_id,
            untrusted_binary_content: true,
            data: Some(data),
            error: None,
            warnings,
            page,
        }
    }

    pub fn failure(operation: &str, image: Option<ImageIdentity>, error: ApiError) -> Self {
        Self {
            schema_version: 1,
            tool: "xref",
            tool_version: env!("CARGO_PKG_VERSION"),
            build_revision: option_env!("XREF_BUILD_COMMIT"),
            image,
            operation: operation.to_owned(),
            confidence: None,
            evidence_id: None,
            untrusted_binary_content: true,
            data: None,
            error: Some(error),
            warnings: Vec::new(),
            page: None,
        }
    }

    pub fn json(&self) -> serde_json::Value {
        let Ok(value) = serde_json::to_value(self) else {
            return self.small_error("serialization_failed", "could not encode the query result");
        };
        if value.to_string().len() <= MAX_RESPONSE_BYTES {
            return value;
        }
        self.small_error("response_too_large", "reduce the page limit")
    }

    fn small_error(&self, code: &str, message: &str) -> serde_json::Value {
        serde_json::json!({"schema_version":1,"tool":"xref","tool_version":env!("CARGO_PKG_VERSION"),
            "build_revision":option_env!("XREF_BUILD_COMMIT"),"image":self.image,"operation":self.operation,
            "confidence":null,"evidence_id":null,"untrusted_binary_content":true,"data":null,
            "error":{"code":code,"message":message},"warnings":[],"page":null})
    }
}

/// The bytes of the target `path`, a file or a member `FILE!NAME`, within `MAX_IMAGE_BYTES`.
fn read(path: &Path) -> Result<Vec<u8>, ApiError> {
    let failed = |error: String| ApiError::new("image_read_failed", error);
    let within = |bytes: u64| {
        if bytes > MAX_IMAGE_BYTES {
            return Err(ApiError::new("image_too_large", "maximum image size is 256 MiB"));
        }
        Ok(())
    };
    let source = crate::members::source(path);
    let file = std::fs::metadata(&source).map_err(|e| failed(e.to_string()))?;
    let data = if file.is_file() {
        within(file.len())?;
        crate::members::read(path).map_err(|e| failed(e.to_string()))?
    } else {
        // A pipe says no size: it is read as far as the limit.
        let mut data = Vec::new();
        let pipe = std::fs::File::open(&source).map_err(|e| failed(e.to_string()))?;
        pipe.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut data).map_err(|e| failed(e.to_string()))?;
        data
    };
    within(data.len() as u64)?;
    Ok(data)
}

impl Analysis {
    pub fn open(path: &Path) -> Result<Self, ApiError> {
        let data = read(path)?;
        let bytes = data.len();
        let mut sha256 = String::with_capacity(64);
        for byte in Sha256::digest(&data) {
            let _ = write!(sha256, "{byte:02x}");
        }
        let image = Image::from_bytes(path, data).map_err(|e| {
            let unsupported = e.downcast_ref::<crate::image_format::InputError>().is_some_and(|e| e.unsupported);
            ApiError::new(if unsupported { "unsupported_image" } else { "invalid_image" }, e.to_string())
        })?;
        let base = image.metadata.base;
        let identity = ImageIdentity {
            sha256,
            bytes,
            format: image.metadata.format(),
            architecture: formats::architecture(&image),
            base_address: format!("{base:#x}"),
            rva_basis: image.metadata.rva_basis(),
        };
        Ok(Self { image, identity, base, field_digest: std::sync::Mutex::new(None) })
    }

    pub fn query(&self, query: &Query, cancellation: &Cancellation) -> Response {
        let operation = query.name();
        match cancellation.checkpoint().and_then(|()| self.execute(query, cancellation)).and_then(|output| {
            cancellation.checkpoint()?;
            Ok(output)
        }) {
            Ok((data, page, mut warnings)) => {
                warnings.extend(self.image.metadata.warnings.iter().copied());
                if page.as_ref().is_some_and(|p| !p.complete && p.next_offset.is_none()) {
                    warnings.push("pagination_window_exhausted");
                }
                Response::success(
                    operation,
                    triage::query_confidence(query),
                    self.identity.clone(),
                    data,
                    page,
                    warnings,
                )
            }
            Err(error) => Response::failure(operation, Some(self.identity.clone()), error),
        }
    }

    pub fn failure(&self, operation: &str, error: ApiError) -> Response {
        Response::failure(operation, Some(self.identity.clone()), error)
    }

    /// Read code as this image's from now on (`Image::set_process_mode`): for a process that
    /// serves this image alone.
    pub fn set_process_mode(&self) {
        self.image.set_process_mode();
    }

    #[must_use]
    pub const fn identity(&self) -> &ImageIdentity {
        &self.identity
    }

    fn address(text: &str) -> Result<u64, ApiError> {
        let digits = text.strip_prefix("0x").filter(|s| !s.is_empty() && s.len() <= 16).ok_or_else(|| {
            ApiError::new("invalid_address", "addresses must be hexadecimal strings starting with 0x")
        })?;
        u64::from_str_radix(digits, 16).map_err(|_| ApiError::new("invalid_address", "invalid hexadecimal address"))
    }

    fn function(&self, text: &str) -> Result<std::ops::Range<u64>, ApiError> {
        let address = Self::address(text)?;
        // An assembly with native code lists that code's functions: a method's IL is in its body.
        let il = self.il_at(Some(text)).and_then(|assembly| {
            assembly.bodies.iter().map(|(range, _)| range).find(|range| range.contains(&address)).cloned()
        });
        let range = il
            .or_else(|| self.image.function_at(address))
            .ok_or_else(|| ApiError::new("no_function", "no unwind function range covers this address"))?;
        if range.start < self.base || self.image.code(&range).is_none() {
            return Err(ApiError::new("invalid_function_range", "unwind range is not backed by mapped file bytes"));
        }
        Ok(range)
    }

    fn function_info(&self, range: &std::ops::Range<u64>) -> FunctionInfo {
        let name = crate::names::at(&self.image, range.start).map(|name| clipped(name, 128));
        FunctionInfo {
            start: format!("{:#x}", range.start),
            end: format!("{:#x}", range.end),
            rva: format!("{:#x}", range.start.saturating_sub(self.base)),
            size_bytes: range.end.saturating_sub(range.start),
            // An arm64 Mach-O is bounded by `LC_FUNCTION_STARTS`: a function ends where the next starts.
            range_origin: if self.image.metadata.arm64 && self.image.metadata.kind == crate::image_format::Kind::MachO {
                "function_starts"
            } else if self.image.metadata.kind == crate::image_format::Kind::Pe {
                // A PE function is bounded by its `.pdata` entry, or by the next function without one.
                if self.image.metadata.function_starts.binary_search(&range.start).is_ok() {
                    "function_starts"
                } else {
                    "pdata"
                }
            } else if self.image.metadata.subprogram_ranges.binary_search(&range.start).is_ok() {
                // No unwind entry covers it: a DWARF subprogram bounds it.
                "dwarf_subprogram"
            } else if self.image.metadata.debug_frame {
                // Free Pascal 3.2.2 writes its unwind entries to `.debug_frame` only.
                "debug_frame_fde"
            } else {
                "eh_frame_fde"
            },
            symbol: name.as_ref().map(|n| n.0.clone()),
            symbol_truncated: name.is_some_and(|n| n.1),
        }
    }
}

type Output = Result<(Data, Option<Pagination>, Vec<&'static str>), ApiError>;

pub fn run_cli(path: &Path, request: &str, out: &mut dyn Write) -> Result<bool, std::io::Error> {
    let response = if request.len() > 65536 {
        Response::failure("invalid_request", None, ApiError::new("invalid_request", "request exceeds 64 KiB"))
    } else {
        match serde_json::from_str::<Query>(request) {
            Err(e) => Response::failure("invalid_request", None, ApiError::new("invalid_request", e.to_string())),
            Ok(query) => match Analysis::open(path) {
                Ok(analysis) => {
                    analysis.image.set_process_mode();
                    analysis.query(&query, &Cancellation::default())
                }
                Err(e) => Response::failure(query.name(), None, e),
            },
        }
    };
    let value = response.json();
    writeln!(out, "{value}")?;
    out.flush()?;
    Ok(value["error"].is_null())
}

#[cfg(test)]
mod tests;
