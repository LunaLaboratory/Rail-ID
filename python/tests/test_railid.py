"""Tests for the ctypes RailID binding.

Run from the repository root after building ``railid-capi``:

    RAILID_LIBRARY=$PWD/railid-capi/target/release/librailid.so \
        pytest python/tests

On Windows PowerShell:

    $env:RAILID_LIBRARY = "$PWD\\railid-capi\\target\\release\\railid.dll"
    pytest python/tests
"""

import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

_PYTHON_ROOT = Path(__file__).resolve().parents[1]
_REPO_ROOT = _PYTHON_ROOT.parent
sys.path.insert(0, str(_PYTHON_ROOT))

import railid  # noqa: E402  (path setup must happen first)


_BASE64URL = re.compile(r"^[A-Za-z0-9_-]+$")


def _assert_encoded(value, length):
    assert isinstance(value, str)
    assert len(value) == length
    assert _BASE64URL.fullmatch(value), value


def _crate_version():
    manifest = _REPO_ROOT / "Cargo.toml"
    if not manifest.is_file():
        return None
    text = manifest.read_text(encoding="utf-8")
    match = re.search(
        r"(?ms)^\[package\]\s*(?:.*?\n)*?^version\s*=\s*\"([^\"]+)\"", text
    )
    return match.group(1) if match else None


def test_abi_version():
    assert railid.abi_version() == 5
    assert railid.ABI_VERSION == 5


def test_version_matches_repository():
    value = railid.version()
    assert isinstance(value, str)
    expected = _crate_version()
    if expected is None:
        assert re.fullmatch(r"\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?", value), value
    else:
        assert value.startswith(expected), (value, expected)


@pytest.mark.parametrize(
    "profile",
    [
        "os-only",
        "OS-ONLY",
        "os_only",
        railid.Profile.OS_ONLY,
        railid.PROFILE_OS_ONLY,
        railid.Profile.OsOnly,
    ],
)
def test_generate_os_only_v1(profile):
    _assert_encoded(railid.generate(profile), railid.ENCODED_LEN)
    assert railid.ENCODED_LEN == 32


@pytest.mark.parametrize(
    "profile",
    ["os-only", railid.Profile.OS_ONLY, railid.PROFILE_OS_ONLY],
)
def test_generate_os_only_v4(profile):
    _assert_encoded(railid.generate_v4(profile), railid.V4_ENCODED_LEN)
    assert railid.V4_ENCODED_LEN == 21


def test_generated_values_are_unique():
    values = {railid.generate("os-only") for _ in range(64)}
    assert len(values) == 64


@pytest.mark.parametrize("count", [0, 1, 100])
def test_generate_many_os_only(count):
    data = railid.generate_many_encoded("os-only", count)
    assert isinstance(data, bytes)
    assert len(data) == count * railid.ENCODED_LEN

    segments = [
        data[offset : offset + railid.ENCODED_LEN].decode("ascii")
        for offset in range(0, len(data), railid.ENCODED_LEN)
    ]
    assert len(segments) == count
    for segment in segments:
        _assert_encoded(segment, 32)
    if count > 1:
        assert len(set(segments)) == count


def test_generate_many_zero_is_noop():
    assert railid.generate_many_encoded("os-only", 0) == b""
    assert railid.generate_many_encoded("tpm", 0) == b""


@pytest.mark.parametrize(
    "call",
    [
        lambda: railid.generate("bogus"),
        lambda: railid.generate_v4("not-a-profile"),
        lambda: railid.generate_many_encoded("bogus", 1),
        lambda: railid.generate(42),
    ],
)
def test_invalid_profile(call):
    with pytest.raises(railid.RailidError) as excinfo:
        call()
    error = excinfo.value
    assert error.code == railid.ErrorCode.InvalidProfile
    assert error.code == railid.RAILID_ERROR_INVALID_PROFILE
    assert "invalid profile" in error.message
    assert "invalid profile" in str(error)


@pytest.mark.parametrize("generate", [railid.generate, railid.generate_v4])
def test_tpm_is_fail_closed(generate):
    try:
        value = generate("tpm")
    except railid.RailidError as error:
        if error.code != railid.ErrorCode.TpmUnavailable:
            raise
        assert error.code == railid.RAILID_ERROR_TPM_UNAVAILABLE
        assert error.message
        assert "TPM" in error.message
    else:
        # A TPM is present and the library was built with --features tpm.
        _assert_encoded(value, 32 if generate is railid.generate else 21)
        pytest.skip("TPM 2.0 is available; fail-closed path not exercised")


def test_tpm_batch_is_fail_closed():
    try:
        data = railid.generate_many_encoded("tpm", 1)
    except railid.RailidError as error:
        if error.code != railid.ErrorCode.TpmUnavailable:
            raise
    else:
        assert len(data) == railid.ENCODED_LEN
        pytest.skip("TPM 2.0 is available; fail-closed path not exercised")


@pytest.mark.parametrize(
    "profile,count",
    [
        ("os-only", railid.MAX_OS_ONLY_BATCH_IDS + 1),
        ("tpm", railid.MAX_TPM_BATCH_IDS + 1),
    ],
)
def test_batch_limits(profile, count):
    with pytest.raises((railid.RailidError, ValueError)) as excinfo:
        railid.generate_many_encoded(profile, count)
    error = excinfo.value
    if isinstance(error, railid.RailidError):
        assert error.code == railid.ErrorCode.CapacityOverflow
        assert "too large" in error.message


def test_batch_rejects_bad_counts():
    with pytest.raises(ValueError):
        railid.generate_many_encoded("os-only", -1)
    with pytest.raises(TypeError):
        railid.generate_many_encoded("os-only", 1.5)
    with pytest.raises(TypeError):
        railid.generate_many_encoded("os-only", True)


def test_error_message_matches_library():
    assert railid.error_message(railid.ErrorCode.Ok) == "ok"
    assert "TPM" in railid.error_message(railid.ErrorCode.TpmUnavailable)
    assert railid.RAILID_OK == 0
    assert railid.RAILID_ERROR_PANIC == -99


def test_reset_after_fork():
    railid.reset_after_fork()
    _assert_encoded(railid.generate("os-only"), railid.ENCODED_LEN)


def test_library_path_is_loaded():
    path = Path(railid.library_path())
    assert path.exists(), path
    if sys.platform == "win32":
        assert path.name.lower() == "railid.dll"
    elif sys.platform == "darwin":
        assert path.name == "librailid.dylib"
    else:
        assert path.name.startswith("librailid.so")


def test_explicit_railid_library_discovery():
    configured = os.environ.get("RAILID_LIBRARY")
    if not configured:
        pytest.skip("RAILID_LIBRARY is not set")

    env = os.environ.copy()
    env["RAILID_LIBRARY"] = configured
    python_path = str(_PYTHON_ROOT)
    if env.get("PYTHONPATH"):
        python_path += os.pathsep + env["PYTHONPATH"]
    env["PYTHONPATH"] = python_path

    script = (
        "import railid;"
        "print(railid.abi_version());"
        "print(railid.library_path())"
    )
    completed = subprocess.run(
        [sys.executable, "-c", script],
        cwd=str(_REPO_ROOT),
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
    )
    assert completed.returncode == 0, completed.stderr
    lines = completed.stdout.splitlines()
    assert lines[0] == "5"

    expected = Path(configured)
    if expected.is_dir():
        if sys.platform == "win32":
            name = "railid.dll"
        elif sys.platform == "darwin":
            name = "librailid.dylib"
        else:
            name = "librailid.so"
        expected = expected / name
    assert Path(lines[1]).resolve() == expected.resolve()


def test_package_has_no_runtime_dependencies():
    manifest = (_PYTHON_ROOT / "pyproject.toml").read_text(encoding="utf-8")
    assert re.search(r"(?ms)^\[project\].*?^dependencies\s*=\s*\[\s*\]", manifest)


def test_generate_v5_widths():
    for function, length in (
        (railid.generate_v5_192, railid.V5_192_ENCODED_LEN),
        (railid.generate_v5_126, railid.V5_126_ENCODED_LEN),
    ):
        value = function(railid.Profile.OS_ONLY)
        assert len(value) == length
        value.encode("ascii")
