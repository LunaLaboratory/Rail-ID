"""Python bindings for RailID through the ``railid-capi`` C ABI.

The package is a thin, dependency-free ``ctypes`` wrapper.  It never falls
back from the TPM profile to OS randomness: a missing TPM is reported as
:class:`RailidError` with code :attr:`ErrorCode.TpmUnavailable`.

The native shared library is loaded lazily on first use.  Set
``RAILID_LIBRARY`` to its path (or to the directory containing it), or build
it into one of the conventional ``target/release`` directories documented in
the package README.
"""

from __future__ import annotations

import ctypes
import ctypes.util
import os
import sys
import threading
from enum import Enum, IntEnum
from pathlib import Path
from typing import List, NoReturn, Optional, Union

__version__ = "5.5.0"

__all__ = [
    "ABI_VERSION",
    "ENCODED_LEN",
    "V4_ENCODED_LEN",
    "MAX_TPM_BATCH_IDS",
    "MAX_OS_ONLY_BATCH_IDS",
    "Profile",
    "ErrorCode",
    "RailidError",
    "LibraryError",
    "PROFILE_TPM",
    "PROFILE_OS_ONLY",
    "PROFILE_TPM_HYBRID",
    "PROFILE_OS_ONLY_DEGRADED",
    "RAILID_PROFILE_TPM_HYBRID",
    "RAILID_PROFILE_OS_ONLY",
    "RAILID_OK",
    "RAILID_ERROR_NULL_POINTER",
    "RAILID_ERROR_BUFFER_TOO_SMALL",
    "RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE",
    "RAILID_ERROR_TPM_UNAVAILABLE",
    "RAILID_ERROR_TPM_RANDOM_FAILURE",
    "RAILID_ERROR_OS_RANDOM_FAILURE",
    "RAILID_ERROR_CAPACITY_OVERFLOW",
    "RAILID_ERROR_INVALID_INPUT",
    "RAILID_ERROR_INVALID_PROFILE",
    "RAILID_ERROR_PANIC",
    "OK",
    "NULL_POINTER",
    "BUFFER_TOO_SMALL",
    "TIMESTAMP_OUT_OF_RANGE",
    "TPM_UNAVAILABLE",
    "TPM_RANDOM_FAILURE",
    "OS_RANDOM_FAILURE",
    "CAPACITY_OVERFLOW",
    "INVALID_INPUT",
    "INVALID_PROFILE",
    "PANIC",
    "TpmUnavailable",
    "TpmRandomFailure",
    "OsRandomFailure",
    "CapacityOverflow",
    "InvalidProfile",
    "abi_version",
    "version",
    "error_message",
    "generate",
    "generate_v4",
    "generate_v5_192",
    "generate_v5_126",
    "generate_many_encoded",
    "reset_after_fork",
    "library_path",
]

#: C ABI revision this wrapper expects (``RAILID_ABI_VERSION``).
ABI_VERSION = 5
#: Bytes in one v1 RailID (192 bits, unpadded Base64URL).
ENCODED_LEN = 32
#: Bytes in one v4 RailID (126 bits, unpadded Base64URL).
V4_ENCODED_LEN = 21
#: Bytes in one timestamp-less v5 RailID (192 / 126 random bits).
V5_192_ENCODED_LEN = 32
V5_126_ENCODED_LEN = 21
#: Largest TPM batch accepted by the C ABI.
MAX_TPM_BATCH_IDS = 1_024
#: Largest OS-only batch accepted by the C ABI.
MAX_OS_ONLY_BATCH_IDS = 1_000_000


class ErrorCode(IntEnum):
    """A documented RailID status code.

    Known codes compare and behave like ``int``.  :class:`RailidError` stores
    an unknown future code as a plain ``int`` instead of rejecting it.
    """

    OK = 0
    NullPointer = -1
    BufferTooSmall = -2
    TimestampOutOfRange = -3
    TpmUnavailable = -4
    TpmRandomFailure = -5
    OsRandomFailure = -6
    CapacityOverflow = -7
    InvalidInput = -8
    InvalidProfile = -9
    Panic = -99

    # Lower-case aliases for callers that prefer the Rust variant spelling.
    Ok = OK
    # Upper-case aliases for callers that follow the C header spelling.
    NULL_POINTER = NullPointer
    BUFFER_TOO_SMALL = BufferTooSmall
    TIMESTAMP_OUT_OF_RANGE = TimestampOutOfRange
    TPM_UNAVAILABLE = TpmUnavailable
    TPM_RANDOM_FAILURE = TpmRandomFailure
    OS_RANDOM_FAILURE = OsRandomFailure
    CAPACITY_OVERFLOW = CapacityOverflow
    INVALID_INPUT = InvalidInput
    INVALID_PROFILE = InvalidProfile
    PANIC = Panic


# C header names, useful when porting code from the C ABI.
RAILID_OK = ErrorCode.OK
RAILID_ERROR_NULL_POINTER = ErrorCode.NullPointer
RAILID_ERROR_BUFFER_TOO_SMALL = ErrorCode.BufferTooSmall
RAILID_ERROR_TIMESTAMP_OUT_OF_RANGE = ErrorCode.TimestampOutOfRange
RAILID_ERROR_TPM_UNAVAILABLE = ErrorCode.TpmUnavailable
RAILID_ERROR_TPM_RANDOM_FAILURE = ErrorCode.TpmRandomFailure
RAILID_ERROR_OS_RANDOM_FAILURE = ErrorCode.OsRandomFailure
RAILID_ERROR_CAPACITY_OVERFLOW = ErrorCode.CapacityOverflow
RAILID_ERROR_INVALID_INPUT = ErrorCode.InvalidInput
RAILID_ERROR_INVALID_PROFILE = ErrorCode.InvalidProfile
RAILID_ERROR_PANIC = ErrorCode.Panic

# Convenient short aliases for the most commonly tested codes.
OK = ErrorCode.OK
NULL_POINTER = ErrorCode.NullPointer
BUFFER_TOO_SMALL = ErrorCode.BufferTooSmall
TIMESTAMP_OUT_OF_RANGE = ErrorCode.TimestampOutOfRange
TPM_UNAVAILABLE = ErrorCode.TpmUnavailable
TPM_RANDOM_FAILURE = ErrorCode.TpmRandomFailure
OS_RANDOM_FAILURE = ErrorCode.OsRandomFailure
CAPACITY_OVERFLOW = ErrorCode.CapacityOverflow
INVALID_INPUT = ErrorCode.InvalidInput
INVALID_PROFILE = ErrorCode.InvalidProfile
PANIC = ErrorCode.Panic
TpmUnavailable = ErrorCode.TpmUnavailable
TpmRandomFailure = ErrorCode.TpmRandomFailure
OsRandomFailure = ErrorCode.OsRandomFailure
CapacityOverflow = ErrorCode.CapacityOverflow
InvalidProfile = ErrorCode.InvalidProfile


class Profile(str, Enum):
    """Generation profile.

    Members are strings, so ``Profile.TPM == "tpm"``.  Plain strings
    ``"tpm"`` and ``"os-only"`` are accepted everywhere a profile is expected.
    """

    TPM = "tpm"
    OS_ONLY = "os-only"
    # Aliases.
    Tpm = TPM
    OsOnly = OS_ONLY
    TPM_HYBRID = TPM
    OS_ONLY_DEGRADED = OS_ONLY

    @classmethod
    def _missing_(cls, value: object) -> Optional["Profile"]:
        if isinstance(value, str):
            normalized = _normalize_profile(value)
            for member in cls:
                if member.value == normalized:
                    return member
        return None

    @property
    def code(self) -> int:
        """C ABI profile selector (0 = TPM hybrid, 1 = OS-only)."""
        if self is Profile.TPM:
            return 0
        if self is Profile.OS_ONLY:
            return 1
        raise AssertionError("unhandled profile: %r" % (self,))

    __str__ = str.__str__

    def __repr__(self) -> str:
        return "Profile.%s" % ("TPM" if self is Profile.TPM else "OS_ONLY")


def _normalize_profile(value: str) -> str:
    text = value.strip().lower().replace("_", "-").replace(" ", "-")
    aliases = {
        "tpm": "tpm",
        "tpm-hybrid": "tpm",
        "hybrid": "tpm",
        "os": "os-only",
        "os-only": "os-only",
        "os-only-degraded": "os-only",
        "degraded": "os-only",
    }
    return aliases.get(text, text)


PROFILE_TPM = Profile.TPM
PROFILE_TPM_HYBRID = Profile.TPM
PROFILE_OS_ONLY = Profile.OS_ONLY
PROFILE_OS_ONLY_DEGRADED = Profile.OS_ONLY
RAILID_PROFILE_TPM_HYBRID = Profile.TPM
RAILID_PROFILE_OS_ONLY = Profile.OS_ONLY


class RailidError(RuntimeError):
    """A failure reported by the RailID C ABI.

    Attributes:
        code: The numeric C status code (negative on failure).
        message: The library's human-readable message, from
            ``railid_error_message``.
        detail: Optional wrapper-added context (for example the rejected
            profile string).
    """

    def __init__(
        self,
        code: int,
        message: Optional[str] = None,
        detail: Optional[str] = None,
    ) -> None:
        numeric = int(code)
        try:
            self.code = ErrorCode(numeric)
        except ValueError:
            # Preserve a future code from a newer library instead of failing
            # while constructing the exception.
            self.code = numeric
        self.message = message if message is not None else error_message(numeric)
        self.detail = detail
        text = "%s (code %d)" % (self.message, self.code)
        if detail:
            text = "%s: %s" % (text, detail)
        super().__init__(text)


class LibraryError(RuntimeError):
    """The RailID shared library could not be found or loaded."""


# ---------------------------------------------------------------------------
# Native library loading
# ---------------------------------------------------------------------------

_LIBRARY: Optional[ctypes.CDLL] = None
_LIBRARY_PATH: Optional[str] = None
_LIBRARY_LOCK = threading.Lock()
_ALPHABET = frozenset(
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
)
_ALPHABET_BYTES = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"


def _library_filename() -> str:
    if sys.platform == "win32":
        return "railid.dll"
    if sys.platform == "darwin":
        return "librailid.dylib"
    return "librailid.so"


def _candidate_paths() -> List[str]:
    """Return candidate paths in discovery order, without duplicates."""
    name = _library_filename()
    package_dir = Path(__file__).resolve().parent
    roots = [
        package_dir,
        package_dir.parent,
        package_dir.parent.parent,
        Path.cwd(),
    ]
    candidates: List[str] = []
    seen = set()
    for root in roots:
        for subdir in ("railid-capi/target/release", "target/release", ""):
            candidate = (root / subdir / name).resolve()
            key = str(candidate).lower() if os.name == "nt" else str(candidate)
            if key not in seen:
                seen.add(key)
                candidates.append(str(candidate))

    found = ctypes.util.find_library("railid")
    if found:
        candidates.append(found)
    return candidates


def _configure(library: ctypes.CDLL) -> None:
    """Declare every signature we use before making a call."""
    try:
        library.railid_abi_version.argtypes = []
        library.railid_abi_version.restype = ctypes.c_uint32

        library.railid_version.argtypes = []
        library.railid_version.restype = ctypes.c_char_p

        library.railid_error_message.argtypes = [ctypes.c_int32]
        library.railid_error_message.restype = ctypes.c_char_p

        for function_name in (
            "railid_generate_encoded",
            "railid_generate_os_only_encoded",
            "railid_v4_generate_encoded",
            "railid_v4_generate_os_only_encoded",
            "railid_v5_192_generate_encoded",
            "railid_v5_192_generate_os_only_encoded",
            "railid_v5_126_generate_encoded",
            "railid_v5_126_generate_os_only_encoded",
        ):
            function = getattr(library, function_name)
            function.argtypes = [ctypes.POINTER(ctypes.c_ubyte), ctypes.c_size_t]
            function.restype = ctypes.c_int32

        library.railid_generate_many_encoded.argtypes = [
            ctypes.c_uint32,
            ctypes.c_size_t,
            ctypes.POINTER(ctypes.c_ubyte),
            ctypes.c_size_t,
        ]
        library.railid_generate_many_encoded.restype = ctypes.c_int32

        library.railid_reset_after_fork.argtypes = []
        library.railid_reset_after_fork.restype = None
    except AttributeError as exc:
        raise AttributeError("missing RailID C ABI symbol: %s" % (exc,)) from exc


def _try_load(path: str) -> ctypes.CDLL:
    library = ctypes.CDLL(path)
    _configure(library)
    abi = int(library.railid_abi_version())
    if abi != ABI_VERSION:
        raise RuntimeError(
            "unsupported RailID C ABI version %d (this package requires %d)"
            % (abi, ABI_VERSION)
        )
    return library


def _library() -> ctypes.CDLL:
    """Load and cache the native library."""
    global _LIBRARY, _LIBRARY_PATH
    if _LIBRARY is not None:
        return _LIBRARY

    with _LIBRARY_LOCK:
        if _LIBRARY is not None:
            return _LIBRARY

        env_path = os.environ.get("RAILID_LIBRARY")
        strict_env = bool(env_path)
        if env_path:
            expanded = os.path.expanduser(os.path.expandvars(env_path))
            if os.path.isdir(expanded):
                expanded = os.path.join(expanded, _library_filename())
            candidates = [expanded]
        else:
            candidates = _candidate_paths()

        failures: List[str] = []
        for candidate in candidates:
            try:
                library = _try_load(candidate)
            except (OSError, AttributeError, RuntimeError) as exc:
                failures.append("%s: %s" % (candidate, exc))
                continue
            _LIBRARY = library
            _LIBRARY_PATH = candidate
            return library

        tried = "\n  ".join(failures) if failures else "  (no candidates)"
        if strict_env:
            raise LibraryError(
                "RAILID_LIBRARY is set but the RailID shared library could not "
                "be loaded from %r:\n  %s" % (env_path, tried)
            )
        raise LibraryError(
            "could not load the RailID shared library (%s). Build it with "
            "`cargo build --manifest-path railid-capi/Cargo.toml --release` and "
            "set RAILID_LIBRARY to the resulting file or directory. Tried:\n  %s"
            % (_library_filename(), tried)
        )


def library_path() -> str:
    """Return the path of the loaded shared library."""
    _library()
    assert _LIBRARY_PATH is not None
    return _LIBRARY_PATH


# ---------------------------------------------------------------------------
# Output validation
# ---------------------------------------------------------------------------


def _validate_encoded_text(text: str, expected: int, what: str) -> None:
    if len(text) != expected:
        raise RuntimeError(
            "unexpected %s length from RailID: expected %d, got %d"
            % (what, expected, len(text))
        )
    for index, character in enumerate(text):
        if character not in _ALPHABET:
            raise RuntimeError(
                "invalid Base64URL character in %s at offset %d: %r"
                % (what, index, character)
            )


def _decode_output(raw: bytes, expected: int, what: str) -> str:
    if len(raw) != expected:
        raise RuntimeError(
            "unexpected %s length from RailID: expected %d, got %d"
            % (what, expected, len(raw))
        )
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as exc:
        raise RuntimeError("non-ASCII %s returned by RailID" % (what,)) from exc
    _validate_encoded_text(text, expected, what)
    return text


def _decode_batch(raw: bytes, count: int) -> bytes:
    expected = count * ENCODED_LEN
    if len(raw) != expected:
        raise RuntimeError(
            "unexpected batch length from RailID: expected %d, got %d"
            % (expected, len(raw))
        )
    # Validate the whole block in one C-level translate call instead of
    # looping over every 32-byte segment in Python. The alphabet is ASCII, so
    # an invalid byte is also a non-ASCII/invalid-character failure.
    invalid = raw.translate(None, _ALPHABET_BYTES)
    if invalid:
        offset = next(
            index for index, byte in enumerate(raw) if byte not in _ALPHABET_BYTES
        )
        raise RuntimeError(
            "invalid Base64URL character in v1 batch at offset %d: %r"
            % (offset, chr(raw[offset]))
        )
    return raw


def _check(status: int) -> None:
    if int(status) != 0:
        raise RailidError(int(status))


def _raise_error(code: int, detail: Optional[str] = None) -> NoReturn:
    raise RailidError(code, detail=detail)


def _coerce_profile(profile: Union[Profile, str]) -> Profile:
    if isinstance(profile, Profile):
        return profile
    if not isinstance(profile, str):
        _raise_error(
            ErrorCode.InvalidProfile,
            "expected Profile or str, got %s" % (type(profile).__name__,),
        )
    try:
        return Profile(profile)
    except (TypeError, ValueError):
        _raise_error(ErrorCode.InvalidProfile, repr(profile))


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------


def abi_version() -> int:
    """Return the C ABI revision of the loaded library."""
    return int(_library().railid_abi_version())


def version() -> str:
    """Return the native library's crate version (for example ``"4.4.0"``)."""
    raw = _library().railid_version()
    if not raw:
        raise RuntimeError("railid_version returned a null pointer")
    return raw.decode("utf-8")


def error_message(code: int) -> str:
    """Return the library's message for a C status code."""
    raw = _library().railid_error_message(ctypes.c_int32(int(code)))
    if not raw:
        raise RuntimeError("railid_error_message returned a null pointer")
    return raw.decode("utf-8", "replace")


def generate(profile: Union[Profile, str] = Profile.TPM) -> str:
    """Generate one 32-character RailID v1 value.

    The TPM profile is fail-closed: if no usable TPM is available this raises
    :class:`RailidError` with :attr:`ErrorCode.TpmUnavailable`.  It never
    silently uses the OS-only profile.
    """
    library = _library()
    selected = _coerce_profile(profile)
    buffer = (ctypes.c_ubyte * ENCODED_LEN)()
    if selected.code == 0:
        status = library.railid_generate_encoded(buffer, ENCODED_LEN)
    else:
        status = library.railid_generate_os_only_encoded(buffer, ENCODED_LEN)
    _check(status)
    return _decode_output(bytes(buffer), ENCODED_LEN, "v1 ID")


def generate_v4(profile: Union[Profile, str] = Profile.TPM) -> str:
    """Generate one 21-character RailID v4 value (126 bits)."""
    library = _library()
    selected = _coerce_profile(profile)
    buffer = (ctypes.c_ubyte * V4_ENCODED_LEN)()
    if selected.code == 0:
        status = library.railid_v4_generate_encoded(buffer, V4_ENCODED_LEN)
    else:
        status = library.railid_v4_generate_os_only_encoded(
            buffer, V4_ENCODED_LEN
        )
    _check(status)
    return _decode_output(bytes(buffer), V4_ENCODED_LEN, "v4 ID")


def generate_v5_192(profile: Union[Profile, str] = Profile.TPM) -> str:
    """Generate one timestamp-less 32-character v5-192 value."""
    library = _library()
    selected = _coerce_profile(profile)
    buffer = (ctypes.c_ubyte * V5_192_ENCODED_LEN)()
    if selected.code == 0:
        status = library.railid_v5_192_generate_encoded(buffer, V5_192_ENCODED_LEN)
    else:
        status = library.railid_v5_192_generate_os_only_encoded(
            buffer, V5_192_ENCODED_LEN
        )
    _check(status)
    return _decode_output(bytes(buffer), V5_192_ENCODED_LEN, "v5-192 ID")


def generate_v5_126(profile: Union[Profile, str] = Profile.TPM) -> str:
    """Generate one timestamp-less 21-character v5-126 value."""
    library = _library()
    selected = _coerce_profile(profile)
    buffer = (ctypes.c_ubyte * V5_126_ENCODED_LEN)()
    if selected.code == 0:
        status = library.railid_v5_126_generate_encoded(buffer, V5_126_ENCODED_LEN)
    else:
        status = library.railid_v5_126_generate_os_only_encoded(
            buffer, V5_126_ENCODED_LEN
        )
    _check(status)
    return _decode_output(bytes(buffer), V5_126_ENCODED_LEN, "v5-126 ID")


def generate_many_encoded(
    profile: Union[Profile, str] = Profile.TPM, count: int = 0
) -> bytes:
    """Generate ``count`` v1 IDs as one contiguous ``32 * count`` byte block.

    A zero count is a successful no-op, matching the C ABI.  The C ABI's
    per-profile batch caps are enforced before allocating, and violations
    raise :class:`RailidError` with
    :attr:`ErrorCode.CapacityOverflow`.
    """
    if isinstance(count, bool) or not isinstance(count, int):
        raise TypeError("count must be an integer")
    if count < 0:
        raise ValueError("count must be non-negative")
    if count == 0:
        return b""

    library = _library()
    selected = _coerce_profile(profile)
    limit = (
        MAX_TPM_BATCH_IDS if selected.code == 0 else MAX_OS_ONLY_BATCH_IDS
    )
    if count > limit:
        _raise_error(
            ErrorCode.CapacityOverflow,
            "count %d exceeds the %s C ABI limit of %d"
            % (
                count,
                "TPM" if selected.code == 0 else "OS-only",
                limit,
            ),
        )

    total = count * ENCODED_LEN
    buffer = (ctypes.c_ubyte * total)()
    status = library.railid_generate_many_encoded(
        ctypes.c_uint32(selected.code),
        ctypes.c_size_t(count),
        buffer,
        ctypes.c_size_t(total),
    )
    _check(status)
    return _decode_batch(bytes(buffer), count)


def reset_after_fork() -> None:
    """Discard cached randomness/timestamps after a ``fork()``."""
    _library().railid_reset_after_fork()
