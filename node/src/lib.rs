//! N-API bindings for RailID.
//!
//! The addon exposes synchronous single-ID/batch APIs and asynchronous batch
//! APIs. Bulk work runs on the libuv thread pool through `AsyncTask`, while
//! the TPM backend remains serialized by its process-wide mutex.

use napi::bindgen_prelude::{
    AsyncTask, Buffer, BufferSlice, JsObjectValue, Object, Result, ToNapiValue, TypeName,
};
use napi::{sys, Env, Task, ValueType};
use napi_derive::napi;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use railid::{Profile, RailId, RailIdError, ENCODED_LEN};

/// Hard cap for encoded batches returned through N-API: 32 MB at 1M v1 IDs
/// (32-byte stride) or 21 MB at 1M v4 IDs (21-byte stride).
const MAX_ENCODED_BATCH_IDS: u32 = 1_000_000;
/// Hard cap for owned JS String arrays (roughly 10-25 MiB at 100k IDs).
const MAX_STRING_BATCH_IDS: u32 = 100_000;
/// TPM calls are synchronous and serialized, so keep Node-side TPM batches short.
const MAX_TPM_BATCH_IDS: u32 = 1_024;
/// Encoded v4 stride: 126 bits as 21 unpadded Base64URL characters.
const V4_ENCODED_LEN: usize = railid::v4::ENCODED_LEN;

fn batch_limit(os_only: Option<bool>, maximum: u32) -> u32 {
    if os_only.unwrap_or(false) {
        maximum
    } else {
        maximum.min(MAX_TPM_BATCH_IDS)
    }
}

fn check_count(count: u32, maximum: u32) -> Result<usize> {
    if count > maximum {
        return Err(napi::Error::from_reason(format!(
            "count {count} exceeds binding limit {maximum}"
        )));
    }
    Ok(count as usize)
}

fn to_napi_error(error: RailIdError) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

fn profile(os_only: Option<bool>) -> Profile {
    if os_only.unwrap_or(false) {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    }
}

/// A batch Buffer whose external allocation is reported to V8.
///
/// napi-rs creates an owned batch Buffer with `napi_create_external_buffer`:
/// the bytes live in Rust and are released by the buffer's finalizer, but the
/// allocation is invisible to V8's external-memory accounting. A 21 MB v4
/// batch therefore adds no GC pressure, so a loop of batches grows RSS without
/// a major collection. This wrapper adjusts the counter when the buffer is
/// handed to JavaScript and attaches a finalizer to that same JS object to
/// subtract it again, so the count is neither double-counted nor leaked.
///
/// `Buffer::from` is used on purpose: `Env::create_buffer_with_data` already
/// adjusts external memory inside napi-rs and would double-count here.
pub struct AccountedBuffer(Buffer);

impl AccountedBuffer {
    /// Report `len` bytes and arrange for the matching subtraction.
    fn register(env: &Env, raw: sys::napi_value, len: usize) -> Result<()> {
        env.adjust_external_memory(len as i64)?;
        let mut object = Object::from_raw(env.raw(), raw);
        if let Err(error) = object.add_finalizer((), len as i64, |context| {
            // The environment may already be shutting down; a failed
            // subtraction only affects bookkeeping at process exit.
            let _ = context.env.adjust_external_memory(-context.hint);
        }) {
            let _ = env.adjust_external_memory(-(len as i64));
            return Err(error);
        }
        Ok(())
    }
}

impl TypeName for AccountedBuffer {
    fn type_name() -> &'static str {
        Buffer::type_name()
    }

    fn value_type() -> ValueType {
        Buffer::value_type()
    }
}

impl ToNapiValue for AccountedBuffer {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> Result<sys::napi_value> {
        let len = value.0.len();
        let raw = unsafe { Buffer::to_napi_value(env, value.0)? };
        if len == 0 {
            return Ok(raw);
        }
        AccountedBuffer::register(&Env::from_raw(env), raw, len)?;
        Ok(raw)
    }
}

/// A 32-byte ASCII RailID encoded as a JavaScript Latin-1 string.
///
/// Encoding directly from the stack avoids a Rust `String` allocation and an
/// extra UTF-8 validation pass in the N-API string conversion.
pub struct Latin1RailId([u8; ENCODED_LEN]);

impl Latin1RailId {
    fn from_id(id: RailId) -> Self {
        let mut bytes = [0u8; ENCODED_LEN];
        id.encode_into(&mut bytes);
        Self(bytes)
    }
}

impl TypeName for Latin1RailId {
    fn type_name() -> &'static str {
        "String"
    }

    fn value_type() -> ValueType {
        ValueType::String
    }
}

impl ToNapiValue for Latin1RailId {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> Result<sys::napi_value> {
        let mut result = ptr::null_mut();
        napi::check_status!(
            unsafe {
                sys::napi_create_string_latin1(
                    env,
                    value.0.as_ptr().cast(),
                    value.0.len() as isize,
                    &mut result,
                )
            },
            "Failed to create a Latin-1 RailID string"
        )?;
        Ok(result)
    }
}

/// Generate one RailID with the TPM hybrid profile.
#[napi]
pub fn generate() -> Result<Latin1RailId> {
    railid::generate()
        .map(Latin1RailId::from_id)
        .map_err(to_napi_error)
}

/// Generate one RailID with the explicitly degraded OS-only profile.
#[napi]
pub fn generate_os_only() -> Result<Latin1RailId> {
    railid::generate_os_only()
        .map(Latin1RailId::from_id)
        .map_err(to_napi_error)
}

/// Generate one RailID with the TPM hybrid profile and return its 32 ASCII
/// bytes as a Buffer, without creating a JavaScript string.
#[napi]
pub fn generate_buffer(env: Env) -> Result<Buffer> {
    railid::generate()
        .map_err(to_napi_error)
        .and_then(|id| encoded_buffer(&env, id))
}

/// Generate one RailID with the OS-only profile and return its 32 ASCII bytes
/// as a Buffer, without creating a JavaScript string.
#[napi]
pub fn generate_os_only_buffer(env: Env) -> Result<Buffer> {
    railid::generate_os_only()
        .map_err(to_napi_error)
        .and_then(|id| encoded_buffer(&env, id))
}

fn encoded_buffer(env: &Env, id: RailId) -> Result<Buffer> {
    let encoded = id.encode_array();
    BufferSlice::copy_from(env, encoded.as_bytes())?.into_buffer(env)
}

fn v4_error(error: railid::v4::Error) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

/// Generate one 126-bit v4 RailID with the TPM hybrid profile.
///
/// The result is 21 characters of unpadded Base64URL. The profile is
/// fail-closed: generation fails with `TpmUnavailable` rather than falling
/// back to the OS CSPRNG.
#[napi]
pub fn generate_v4() -> Result<Latin1Fixed<21>> {
    let id = railid::v4::Id126::generate(Profile::TpmHybrid).map_err(v4_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one 126-bit v4 RailID with the explicitly degraded OS-only profile.
#[napi]
pub fn generate_v4_os_only() -> Result<Latin1Fixed<21>> {
    let id = railid::v4::Id126::generate_os_only().map_err(v4_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one 126-bit v4 RailID as 21 ASCII bytes with the TPM hybrid profile.
#[napi]
pub fn generate_v4_buffer(env: Env) -> Result<Buffer> {
    let id = railid::v4::Id126::generate(Profile::TpmHybrid).map_err(v4_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}

/// Generate one 126-bit v4 RailID as 21 ASCII bytes with the OS-only profile.
#[napi]
pub fn generate_v4_buffer_os_only(env: Env) -> Result<Buffer> {
    let id = railid::v4::Id126::generate_os_only().map_err(v4_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}


fn v5_error(error: railid::v5::Error) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

/// Generate one timestamp-less 192-bit v5 RailID (32 characters) with TPM hybrid.
#[napi(js_name = "generateV5192")]
pub fn generate_v5_192() -> Result<Latin1Fixed<32>> {
    let id = railid::v5::Id192::generate(Profile::TpmHybrid).map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one timestamp-less 192-bit v5 RailID with the OS-only profile.
#[napi(js_name = "generateV5192OsOnly")]
pub fn generate_v5_192_os_only() -> Result<Latin1Fixed<32>> {
    let id = railid::v5::Id192::generate_os_only().map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one timestamp-less 126-bit v5 RailID (21 characters) with TPM hybrid.
#[napi(js_name = "generateV5126")]
pub fn generate_v5_126() -> Result<Latin1Fixed<21>> {
    let id = railid::v5::Id126::generate(Profile::TpmHybrid).map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one timestamp-less 126-bit v5 RailID with the OS-only profile.
#[napi(js_name = "generateV5126OsOnly")]
pub fn generate_v5_126_os_only() -> Result<Latin1Fixed<21>> {
    let id = railid::v5::Id126::generate_os_only().map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate one v5-192 value as 32 ASCII bytes with the TPM hybrid profile.
#[napi(js_name = "generateV5192Buffer")]
pub fn generate_v5_192_buffer(env: Env) -> Result<Buffer> {
    let id = railid::v5::Id192::generate(Profile::TpmHybrid).map_err(v5_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}

/// Generate one v5-192 value as 32 ASCII bytes with the OS-only profile.
#[napi(js_name = "generateV5192BufferOsOnly")]
pub fn generate_v5_192_buffer_os_only(env: Env) -> Result<Buffer> {
    let id = railid::v5::Id192::generate_os_only().map_err(v5_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}

/// Generate one v5-126 value as 21 ASCII bytes with the TPM hybrid profile.
#[napi(js_name = "generateV5126Buffer")]
pub fn generate_v5_126_buffer(env: Env) -> Result<Buffer> {
    let id = railid::v5::Id126::generate(Profile::TpmHybrid).map_err(v5_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}

/// Generate one v5-126 value as 21 ASCII bytes with the OS-only profile.
#[napi(js_name = "generateV5126BufferOsOnly")]
pub fn generate_v5_126_buffer_os_only(env: Env) -> Result<Buffer> {
    let id = railid::v5::Id126::generate_os_only().map_err(v5_error)?;
    BufferSlice::copy_from(&env, id.encode_array().as_bytes())?.into_buffer(&env)
}

/// Generate `count` v5-192 IDs as one contiguous `count * 32` Buffer.
#[napi(js_name = "generateV5192ManyEncoded", catch_unwind)]
pub fn generate_v5_192_many_encoded(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS.min(MAX_TPM_BATCH_IDS))?;
    railid::v5::generate_many_192_encoded(count, Profile::TpmHybrid)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v5_error)
}

/// Generate `count` v5-192 IDs with the OS-only profile.
#[napi(js_name = "generateV5192ManyEncodedOsOnly", catch_unwind)]
pub fn generate_v5_192_many_encoded_os_only(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS)?;
    railid::v5::generate_many_192_encoded(count, Profile::OsOnlyDegraded)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v5_error)
}

/// Generate `count` v5-126 IDs as one contiguous `count * 21` Buffer.
#[napi(js_name = "generateV5126ManyEncoded", catch_unwind)]
pub fn generate_v5_126_many_encoded(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS.min(MAX_TPM_BATCH_IDS))?;
    railid::v5::generate_many_126_encoded(count, Profile::TpmHybrid)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v5_error)
}

/// Generate `count` v5-126 IDs with the OS-only profile.
#[napi(js_name = "generateV5126ManyEncodedOsOnly", catch_unwind)]
pub fn generate_v5_126_many_encoded_os_only(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS)?;
    railid::v5::generate_many_126_encoded(count, Profile::OsOnlyDegraded)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v5_error)
}

/// Validate a v5-192 string and return its canonical spelling.
#[napi(js_name = "decodeV5192")]
pub fn decode_v5_192(input: String) -> Result<Latin1Fixed<32>> {
    let id = railid::v5::Id192::decode(&input).map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Validate a v5-126 string and return its canonical spelling.
#[napi(js_name = "decodeV5126")]
pub fn decode_v5_126(input: String) -> Result<Latin1Fixed<21>> {
    let id = railid::v5::Id126::decode(&input).map_err(v5_error)?;
    Ok(Latin1Fixed(*id.encode_array().as_bytes()))
}

/// Generate `count` v4 IDs as one contiguous Base64URL Buffer (`count * 21`).
///
/// The TPM hybrid profile is fail-closed, and the batch is capped at 1,024 IDs
/// because TPM access is synchronous.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS.min(MAX_TPM_BATCH_IDS))?;
    railid::v4::generate_many_encoded(count, Profile::TpmHybrid)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v4_error)
}

/// Generate `count` v4 IDs as one contiguous Base64URL Buffer (`count * 21`)
/// with the explicitly degraded OS-only profile.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded_os_only(count: u32) -> Result<AccountedBuffer> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS)?;
    railid::v4::generate_many_encoded(count, Profile::OsOnlyDegraded)
        .map(|bytes| AccountedBuffer(Buffer::from(bytes)))
        .map_err(v4_error)
}

/// Generate `count` v4 IDs asynchronously with the TPM hybrid profile.
///
/// The batch runs on a libuv worker thread and resolves to one contiguous
/// `count * 21` Buffer. TPM access is still serialized by its process-wide
/// mutex, and the batch is capped at 1,024 IDs.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded_async(count: u32) -> Result<AsyncTask<GenerateV4ManyEncodedTask>> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS.min(MAX_TPM_BATCH_IDS))?;
    Ok(AsyncTask::new(GenerateV4ManyEncodedTask {
        count,
        profile: Profile::TpmHybrid,
    }))
}

/// Generate `count` v4 IDs asynchronously with the OS-only profile.
///
/// The batch runs on a libuv worker thread and resolves to one contiguous
/// `count * 21` Buffer. Capped at 1,000,000 IDs.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded_os_only_async(
    count: u32,
) -> Result<AsyncTask<GenerateV4ManyEncodedTask>> {
    let count = check_count(count, MAX_ENCODED_BATCH_IDS)?;
    Ok(AsyncTask::new(GenerateV4ManyEncodedTask {
        count,
        profile: Profile::OsOnlyDegraded,
    }))
}

/// Derive and validate a v4 batch count from a caller-provided Buffer.
fn v4_into_count(buffer: &Buffer, maximum: u32) -> Result<u32> {
    if !buffer.len().is_multiple_of(V4_ENCODED_LEN) {
        return Err(napi::Error::from_reason(
            "buffer length must be a multiple of 21",
        ));
    }
    let count = u32::try_from(buffer.len() / V4_ENCODED_LEN)
        .map_err(|_| napi::Error::from_reason("buffer is too large"))?;
    check_count(count, maximum)?;
    Ok(count)
}

/// Generate v4 IDs with the TPM hybrid profile into a caller-provided Buffer.
///
/// The buffer length must be an exact multiple of 21, which determines the
/// count; the TPM hybrid profile is fail-closed and capped at 1,024 IDs.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded_into(mut buffer: Buffer) -> Result<()> {
    let max = MAX_ENCODED_BATCH_IDS.min(MAX_TPM_BATCH_IDS);
    let count = v4_into_count(&buffer, max)?;
    railid::v4::generate_many_encoded_into(count as usize, Profile::TpmHybrid, &mut buffer)
        .map_err(v4_error)
}

/// Generate v4 IDs with the OS-only profile into a caller-provided Buffer.
///
/// The buffer length must be an exact multiple of 21, which determines the
/// count. Capped at 1,000,000 IDs.
#[napi(catch_unwind)]
pub fn generate_v4_many_encoded_os_only_into(mut buffer: Buffer) -> Result<()> {
    let count = v4_into_count(&buffer, MAX_ENCODED_BATCH_IDS)?;
    railid::v4::generate_many_encoded_into(count as usize, Profile::OsOnlyDegraded, &mut buffer)
        .map_err(v4_error)
}

/// Generate `count` IDs as a JavaScript string array.
#[napi(catch_unwind)]
pub fn generate_many(count: u32, os_only: Option<bool>) -> Result<Vec<Latin1RailId>> {
    let count = check_count(count, batch_limit(os_only, MAX_STRING_BATCH_IDS))?;
    railid::generate_many(count, profile(os_only))
        .map(|ids| ids.into_iter().map(Latin1RailId::from_id).collect())
        .map_err(to_napi_error)
}

/// Generate `count` IDs as one contiguous Base64URL Buffer (`count * 32` bytes).
#[napi(catch_unwind)]
pub fn generate_many_encoded(count: u32, os_only: Option<bool>) -> Result<Buffer> {
    let count = check_count(count, batch_limit(os_only, MAX_ENCODED_BATCH_IDS))?;
    railid::generate_many_encoded_batch(count, profile(os_only))
        .map(|batch| Buffer::from(batch.into_bytes()))
        .map_err(to_napi_error)
}

/// Generate `count` IDs into a caller-provided Buffer (`count * 32` bytes).
#[napi(catch_unwind)]
pub fn generate_many_encoded_into(mut buffer: Buffer, os_only: Option<bool>) -> Result<()> {
    if !buffer.len().is_multiple_of(ENCODED_LEN) {
        return Err(napi::Error::from_reason(
            "buffer length must be a multiple of 32",
        ));
    }
    let count = u32::try_from(buffer.len() / ENCODED_LEN)
        .map_err(|_| napi::Error::from_reason("buffer is too large"))?;
    check_count(count, batch_limit(os_only, MAX_ENCODED_BATCH_IDS))?;
    railid::generate_many_encoded_into(count as usize, profile(os_only), &mut buffer)
        .map_err(to_napi_error)
}

/// Generate `count` IDs asynchronously as a JavaScript string array.
#[napi(catch_unwind)]
pub fn generate_many_async(
    count: u32,
    os_only: Option<bool>,
) -> Result<AsyncTask<GenerateManyTask>> {
    let count = check_count(count, batch_limit(os_only, MAX_STRING_BATCH_IDS))?;
    Ok(AsyncTask::new(GenerateManyTask {
        count,
        profile: profile(os_only),
    }))
}

/// Generate `count` IDs asynchronously as one contiguous Base64URL Buffer.
#[napi(catch_unwind)]
pub fn generate_many_encoded_async(
    count: u32,
    os_only: Option<bool>,
) -> Result<AsyncTask<GenerateManyEncodedTask>> {
    let count = check_count(count, batch_limit(os_only, MAX_ENCODED_BATCH_IDS))?;
    Ok(AsyncTask::new(GenerateManyEncodedTask {
        count,
        profile: profile(os_only),
    }))
}

/// Decoded RailID fields.
#[napi(object)]
pub struct DecodedRailId {
    /// Timestamp as Unix milliseconds. Safe as a JavaScript number until year 15907.
    pub timestamp_ms: f64,
    /// 150-bit random field as 38 lowercase hex characters.
    pub random_hex: String,
    /// Canonical 32-character Base64URL encoding.
    pub encoded: String,
}

/// Decode and validate a RailID.
#[napi]
pub fn decode(input: String) -> Result<DecodedRailId> {
    let id = RailId::decode(&input).map_err(to_napi_error)?;
    Ok(DecodedRailId {
        timestamp_ms: id.timestamp_millis() as f64,
        random_hex: hex(&id.random()),
        encoded: id.encode(),
    })
}

/// RailID crate version.
#[napi]
pub fn version() -> String {
    railid::VERSION.to_owned()
}

/// Native backend compiled into this addon: `"tpm"` or `"os-only"`.
#[napi]
pub fn backend() -> String {
    if cfg!(feature = "tpm") {
        "tpm".to_owned()
    } else {
        "os-only".to_owned()
    }
}

pub struct GenerateManyTask {
    count: usize,
    profile: Profile,
}

/// A panic in a libuv worker would otherwise unwind across `extern "C"` and
/// abort the process; `#[napi(catch_unwind)]` only covers the JS-thread entry.
fn guard_worker<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(result) => result,
        Err(_) => Err(napi::Error::from_reason(
            "panic while generating a batch on the worker thread",
        )),
    }
}

impl Task for GenerateManyTask {
    type Output = Vec<Latin1RailId>;
    type JsValue = Vec<Latin1RailId>;

    fn compute(&mut self) -> Result<Self::Output> {
        guard_worker(|| {
            railid::generate_many(self.count, self.profile)
                .map(|ids| ids.into_iter().map(Latin1RailId::from_id).collect())
                .map_err(to_napi_error)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

pub struct GenerateManyEncodedTask {
    count: usize,
    profile: Profile,
}

impl Task for GenerateManyEncodedTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        guard_worker(|| {
            railid::generate_many_encoded_batch(self.count, self.profile)
                .map(|batch| batch.into_bytes())
                .map_err(to_napi_error)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

pub struct GenerateV4ManyEncodedTask {
    count: usize,
    profile: Profile,
}

impl Task for GenerateV4ManyEncodedTask {
    type Output = Vec<u8>;
    type JsValue = AccountedBuffer;

    fn compute(&mut self) -> Result<Self::Output> {
        guard_worker(|| {
            railid::v4::generate_many_encoded(self.count, self.profile).map_err(v4_error)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(AccountedBuffer(Buffer::from(output)))
    }
}

pub struct V2GenerateManyTask {
    format: railid::v2::Format,
    count: usize,
    profile: Profile,
}

impl Task for V2GenerateManyTask {
    type Output = railid::v2::EncodedBatch;
    type JsValue = Latin1V2Batch;

    fn compute(&mut self) -> Result<Self::Output> {
        guard_worker(|| {
            railid::v2::generate_many_encoded(&self.format, self.count, self.profile)
                .map_err(v2_error)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Latin1V2Batch(output))
    }
}

pub struct V2GenerateManyEncodedTask {
    format: railid::v2::Format,
    count: usize,
    profile: Profile,
}

impl Task for V2GenerateManyEncodedTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        guard_worker(|| {
            railid::v2::generate_many_encoded(&self.format, self.count, self.profile)
                .map(|batch| batch.into_bytes())
                .map_err(v2_error)
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn v2_error(error: railid::v2::Error) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

fn v2_format_from(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    quiet: bool,
) -> Result<railid::v2::Format> {
    let total_bits = u16::try_from(total_bits)
        .map_err(|_| napi::Error::from_reason("total_bits out of range"))?;
    let selection = match mode {
        0 => railid::v2::TimeSelection::Default,
        1 => railid::v2::TimeSelection::None,
        2 => {
            let index = tick.ok_or_else(|| {
                napi::Error::from_reason("tick is required when time is specified")
            })?;
            let index = u8::try_from(index)
                .map_err(|_| napi::Error::from_reason("tick index out of range"))?;
            let tick = railid::v2::Tick::from_index(index)
                .ok_or_else(|| napi::Error::from_reason("invalid tick index"))?;
            let bits = match timestamp_bits {
                Some(bits) => u8::try_from(bits)
                    .map_err(|_| napi::Error::from_reason("timestamp_bits out of range"))?,
                None => tick.conventional_bits(),
            };
            railid::v2::TimeSelection::Specified(railid::v2::TimeSpec::new(tick, bits))
        }
        _ => {
            return Err(napi::Error::from_reason(
                "mode must be 0 (default), 1 (none), or 2 (custom)",
            ))
        }
    };
    let allow_custom = force.unwrap_or(false);
    if quiet {
        railid::v2::Format::build_quiet(total_bits, selection, allow_custom).map_err(v2_error)
    } else {
        railid::v2::Format::build(total_bits, selection, allow_custom).map_err(v2_error)
    }
}

/// One v2 format warning.
#[napi(object)]
pub struct V2WarningInfo {
    /// Stable warning code.
    pub code: String,
    /// Human-readable reason.
    pub reason: String,
}

/// A normalized v2 format description.
#[napi(object)]
pub struct V2FormatInfo {
    /// Total length in bits.
    pub total_bits: u32,
    /// Timestamp field width in bits.
    pub timestamp_bits: u32,
    /// Random field width in bits.
    pub random_bits: u32,
    /// Tick name, or `null` when the format has no timestamp.
    pub tick: Option<String>,
    /// Encoded length in characters.
    pub encoded_len: u32,
    /// Warnings attached to the format.
    pub warnings: Vec<V2WarningInfo>,
}

/// Decoded v2 fields. Timestamps are decimal strings for full precision.
#[napi(object)]
pub struct V2Decoded {
    /// Canonical encoding.
    pub encoded: String,
    /// Total length in bits.
    pub bits: u32,
    /// Timestamp width in bits.
    pub timestamp_bits: u32,
    /// Random field width in bits.
    pub random_bits: u32,
    /// Tick count as a decimal string, or `null`.
    pub ticks: Option<String>,
    /// Unix milliseconds as a decimal string, or `null`.
    pub timestamp_ms: Option<String>,
    /// Unix microseconds as a decimal string, or `null`.
    pub timestamp_us: Option<String>,
    /// Random field as lowercase hexadecimal.
    pub random_hex: String,
}

/// Normalize and validate a v2 format.
#[napi]
pub fn v2_format(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
) -> Result<V2FormatInfo> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, false)?;
    Ok(V2FormatInfo {
        total_bits: u32::from(format.total_bits()),
        timestamp_bits: u32::from(format.timestamp_bits()),
        random_bits: u32::from(format.random_bits()),
        tick: format.tick().map(|tick| tick.name().to_owned()),
        encoded_len: format.encoded_len() as u32,
        warnings: format
            .warnings()
            .iter()
            .map(|warning| V2WarningInfo {
                code: warning.code().as_str().to_owned(),
                reason: warning.reason().to_owned(),
            })
            .collect(),
    })
}

/// A v2 encoded value as a Latin-1 N-API string.
pub struct Latin1V2Id(railid::v2::EncodedId);

impl TypeName for Latin1V2Id {
    fn type_name() -> &'static str {
        "String"
    }

    fn value_type() -> ValueType {
        ValueType::String
    }
}

impl ToNapiValue for Latin1V2Id {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> Result<sys::napi_value> {
        let mut result = ptr::null_mut();
        napi::check_status!(
            unsafe {
                sys::napi_create_string_latin1(
                    env,
                    value.0.as_bytes().as_ptr().cast(),
                    value.0.as_bytes().len() as isize,
                    &mut result,
                )
            },
            "Failed to create a Latin-1 v2 RailID string"
        )?;
        Ok(result)
    }
}

/// A fixed-length encoded preset as a Latin-1 N-API string.
pub struct Latin1Fixed<const N: usize>([u8; N]);

impl<const N: usize> TypeName for Latin1Fixed<N> {
    fn type_name() -> &'static str {
        "String"
    }

    fn value_type() -> ValueType {
        ValueType::String
    }
}

impl<const N: usize> ToNapiValue for Latin1Fixed<N> {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> Result<sys::napi_value> {
        let mut result = ptr::null_mut();
        napi::check_status!(
            unsafe {
                sys::napi_create_string_latin1(
                    env,
                    value.0.as_ptr().cast(),
                    N as isize,
                    &mut result,
                )
            },
            "Failed to create a fixed Latin-1 v2 RailID string"
        )?;
        Ok(result)
    }
}

/// A batch of encoded v2 values as a Latin-1 N-API string array.
pub struct Latin1V2Batch(railid::v2::EncodedBatch);

impl TypeName for Latin1V2Batch {
    fn type_name() -> &'static str {
        "Array"
    }

    fn value_type() -> ValueType {
        ValueType::Object
    }
}

impl ToNapiValue for Latin1V2Batch {
    unsafe fn to_napi_value(env: sys::napi_env, value: Self) -> Result<sys::napi_value> {
        let len = value.0.len();
        let stride = value.0.encoded_len();
        let bytes = value.0.as_bytes();
        let mut array = ptr::null_mut();
        napi::check_status!(
            unsafe { sys::napi_create_array_with_length(env, len, &mut array) },
            "Failed to create a v2 batch array"
        )?;

        for (index, chunk) in bytes.chunks_exact(stride).enumerate() {
            let mut string = ptr::null_mut();
            napi::check_status!(
                unsafe {
                    sys::napi_create_string_latin1(
                        env,
                        chunk.as_ptr().cast(),
                        stride as isize,
                        &mut string,
                    )
                },
                "Failed to create a v2 batch string"
            )?;
            napi::check_status!(
                unsafe { sys::napi_set_element(env, array, index as u32, string) },
                "Failed to set a v2 batch element"
            )?;
        }
        Ok(array)
    }
}

/// Generate one v2 value.
#[napi]
pub fn v2_generate(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    degraded: Option<bool>,
) -> Result<Latin1V2Id> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let profile = if degraded.unwrap_or(false) {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    let id = railid::v2::generate_with_profile(&format, profile).map_err(v2_error)?;
    Ok(Latin1V2Id(id.encode_array()))
}

/// Generate `count` v2 values as a string array.
#[napi(catch_unwind)]
pub fn v2_generate_many(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    count: u32,
    degraded: Option<bool>,
) -> Result<Latin1V2Batch> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let degraded = degraded.unwrap_or(false);
    check_count(count, batch_limit(Some(degraded), MAX_ENCODED_BATCH_IDS))?;
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    railid::v2::generate_many_encoded(&format, count as usize, profile)
        .map(Latin1V2Batch)
        .map_err(v2_error)
}

/// Generate `count` v2 values as one contiguous Buffer (`count * encoded_len`).
#[napi(catch_unwind)]
pub fn v2_generate_many_encoded(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    count: u32,
    degraded: Option<bool>,
) -> Result<Buffer> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let degraded = degraded.unwrap_or(false);
    check_count(count, batch_limit(Some(degraded), MAX_ENCODED_BATCH_IDS))?;
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    railid::v2::generate_many_encoded(&format, count as usize, profile)
        .map(|batch| Buffer::from(batch.into_bytes()))
        .map_err(v2_error)
}

/// Generate `count` v2 values asynchronously as a string array.
///
/// The format is validated on the JS thread; the batch then runs on a libuv
/// worker thread. The TPM hybrid profile stays fail-closed, and the batch uses
/// the same caps as the synchronous v2 batch APIs (1,024 TPM / 1,000,000
/// OS-only).
#[napi(catch_unwind)]
pub fn v2_generate_many_async(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    count: u32,
    degraded: Option<bool>,
) -> Result<AsyncTask<V2GenerateManyTask>> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let degraded = degraded.unwrap_or(false);
    let count = check_count(count, batch_limit(Some(degraded), MAX_ENCODED_BATCH_IDS))?;
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    Ok(AsyncTask::new(V2GenerateManyTask {
        format,
        count,
        profile,
    }))
}

/// Generate `count` v2 values asynchronously as one contiguous Buffer
/// (`count * encoded_len`).
///
/// The format is validated on the JS thread; the batch then runs on a libuv
/// worker thread. The TPM hybrid profile stays fail-closed, and the batch uses
/// the same caps as the synchronous v2 batch APIs (1,024 TPM / 1,000,000
/// OS-only).
#[napi(catch_unwind)]
pub fn v2_generate_many_encoded_async(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    count: u32,
    degraded: Option<bool>,
) -> Result<AsyncTask<V2GenerateManyEncodedTask>> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let degraded = degraded.unwrap_or(false);
    let count = check_count(count, batch_limit(Some(degraded), MAX_ENCODED_BATCH_IDS))?;
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    Ok(AsyncTask::new(V2GenerateManyEncodedTask {
        format,
        count,
        profile,
    }))
}

/// Generate `count` v2 values into a caller-provided Buffer.
#[allow(clippy::too_many_arguments)]
#[napi(catch_unwind)]
pub fn v2_generate_many_encoded_into(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    count: u32,
    degraded: Option<bool>,
    mut buffer: Buffer,
) -> Result<()> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let degraded = degraded.unwrap_or(false);
    check_count(count, batch_limit(Some(degraded), MAX_ENCODED_BATCH_IDS))?;
    let expected = (count as usize)
        .checked_mul(format.encoded_len())
        .ok_or_else(|| napi::Error::from_reason("buffer is too large"))?;
    if buffer.len() != expected {
        return Err(napi::Error::from_reason(
            "buffer length must be count * encodedLen",
        ));
    }
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    railid::v2::generate_many_encoded_into(&format, count as usize, profile, &mut buffer)
        .map_err(v2_error)
}

/// Unpack the single-integer format descriptor used by the custom path.
///
/// Layout: bits 0..10, mode 11..12, tick 13..15 (7 = absent), timestamp bits
/// 16..22 (127 = absent), force bit 23, degraded bit 24.
fn unpack_v2_packed(packed: u32) -> (u32, u32, Option<u32>, Option<u32>, bool, bool) {
    let total_bits = packed & 0x7FF;
    let mode = (packed >> 11) & 0x3;
    let tick = (packed >> 13) & 0x7;
    let timestamp_bits = (packed >> 16) & 0x7F;
    let force = packed & (1 << 23) != 0;
    let degraded = packed & (1 << 24) != 0;
    (
        total_bits,
        mode,
        (tick != 7).then_some(tick),
        (timestamp_bits != 127).then_some(timestamp_bits),
        force,
        degraded,
    )
}

fn v2_packed_id(packed: u32) -> Result<railid::v2::Id> {
    let (total_bits, mode, tick, timestamp_bits, force, degraded) = unpack_v2_packed(packed);
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, Some(force), true)?;
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    railid::v2::generate_with_profile(&format, profile).map_err(v2_error)
}

/// Generate one custom-format value from a packed descriptor.
#[napi]
pub fn v2_generate_packed(packed: u32) -> Result<Latin1V2Id> {
    let id = v2_packed_id(packed)?;
    Ok(Latin1V2Id(id.encode_array()))
}

/// Generate one custom-format value as 3-171 ASCII bytes from a packed descriptor.
#[napi]
pub fn v2_generate_buffer_packed(packed: u32) -> Result<Buffer> {
    let id = v2_packed_id(packed)?;
    Ok(Buffer::from(id.encode_array().as_bytes().to_vec()))
}

/// Generate one v2 preset value without revalidating the format.
///
/// `packed` holds the preset index in the low byte and the OS-only profile in
/// bit 8. Packing both into one integer keeps the single-ID N-API boundary
/// cheap; argument marshalling was a measurable part of the B32 hot path.
#[napi]
pub fn v2_generate_preset(packed: u32) -> Result<Latin1V2Id> {
    generate_preset_impl(packed & 0xFF, packed & 0x100 != 0)
}

fn generate_preset_impl(preset: u32, degraded: bool) -> Result<Latin1V2Id> {
    let preset = railid::v2::Preset::ALL
        .get(preset as usize)
        .copied()
        .ok_or_else(|| napi::Error::from_reason("invalid preset index"))?;
    let format = railid::v2::Format::preset(preset);
    let profile = if degraded {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    let id = railid::v2::generate_with_profile(&format, profile).map_err(v2_error)?;
    Ok(Latin1V2Id(id.encode_array()))
}

/// Generate the B32 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b32_os() -> Result<Latin1Fixed<6>> {
    let encoded = railid::v2::generate_encoded_preset::<4, 6>(
        railid::v2::Preset::B32,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate the B64 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b64_os() -> Result<Latin1Fixed<11>> {
    let encoded = railid::v2::generate_encoded_preset::<8, 11>(
        railid::v2::Preset::B64,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate the B126 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b126_os() -> Result<Latin1Fixed<21>> {
    let encoded = railid::v2::generate_encoded_preset::<16, 21>(
        railid::v2::Preset::B126,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate the B192 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b192_os() -> Result<Latin1Fixed<32>> {
    let encoded = railid::v2::generate_encoded_preset::<24, 32>(
        railid::v2::Preset::B192,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate the B256 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b256_os() -> Result<Latin1Fixed<43>> {
    let encoded = railid::v2::generate_encoded_preset::<32, 43>(
        railid::v2::Preset::B256,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate the B512 preset with the OS-only profile and no N-API arguments.
#[napi]
pub fn v2_internal_preset_b512_os() -> Result<Latin1Fixed<86>> {
    let encoded = railid::v2::generate_encoded_preset::<64, 86>(
        railid::v2::Preset::B512,
        Profile::OsOnlyDegraded,
    )
    .map_err(v2_error)?;
    Ok(Latin1Fixed(encoded))
}

/// Generate one v2 preset value as 3-171 ASCII bytes.
#[napi]
pub fn v2_generate_preset_buffer(packed: u32) -> Result<Buffer> {
    let preset = railid::v2::Preset::ALL
        .get((packed & 0xFF) as usize)
        .copied()
        .ok_or_else(|| napi::Error::from_reason("invalid preset index"))?;
    let format = railid::v2::Format::preset(preset);
    let profile = if packed & 0x100 != 0 {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    let id = railid::v2::generate_with_profile(&format, profile).map_err(v2_error)?;
    Ok(Buffer::from(id.encode_array().as_bytes().to_vec()))
}

/// Generate one v2 value as 3-171 ASCII bytes.
#[napi]
pub fn v2_generate_buffer(
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
    degraded: Option<bool>,
) -> Result<Buffer> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let profile = if degraded.unwrap_or(false) {
        Profile::OsOnlyDegraded
    } else {
        Profile::TpmHybrid
    };
    let id = railid::v2::generate_with_profile(&format, profile).map_err(v2_error)?;
    Ok(Buffer::from(id.encode_array().as_bytes().to_vec()))
}

/// Decode and validate a v2 value with the expected format.
#[napi]
pub fn v2_decode(
    input: String,
    total_bits: u32,
    mode: u32,
    tick: Option<u32>,
    timestamp_bits: Option<u32>,
    force: Option<bool>,
) -> Result<V2Decoded> {
    let format = v2_format_from(total_bits, mode, tick, timestamp_bits, force, true)?;
    let id = railid::v2::decode(&format, &input).map_err(v2_error)?;
    Ok(V2Decoded {
        encoded: id.encode(),
        bits: u32::from(id.bits()),
        timestamp_bits: u32::from(id.timestamp_bits()),
        random_bits: u32::from(id.random_bits()),
        ticks: id.timestamp_ticks().map(|value| value.to_string()),
        timestamp_ms: id.timestamp_ms().map(|value| value.to_string()),
        timestamp_us: id.timestamp_us().map(|value| value.to_string()),
        random_hex: id.random_hex(),
    })
}
