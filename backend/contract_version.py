"""Contract schema-version compatibility helpers for backend tooling."""

from __future__ import annotations

from collections.abc import Callable

try:
    from .config import get_config
except ImportError:  # pragma: no cover - direct script execution
    from config import get_config


def _schema_bounds() -> tuple[int, int]:
    config = get_config()
    return config.escrow_supported_schema_min, config.escrow_supported_schema_max


SUPPORTED_CONTRACT_SCHEMA_MIN, SUPPORTED_CONTRACT_SCHEMA_MAX = _schema_bounds()


class UnsupportedContractVersionError(RuntimeError):
    """Raised when a deployed escrow contract schema is not supported."""


def is_supported_contract_version(
    version: object,
    minimum: int = SUPPORTED_CONTRACT_SCHEMA_MIN,
    maximum: int = SUPPORTED_CONTRACT_SCHEMA_MAX,
) -> bool:
    return (
        isinstance(version, int)
        and not isinstance(version, bool)
        and minimum <= version <= maximum
    )


def assert_supported_contract_version(
    version: object,
    minimum: int = SUPPORTED_CONTRACT_SCHEMA_MIN,
    maximum: int = SUPPORTED_CONTRACT_SCHEMA_MAX,
) -> int:
    if not is_supported_contract_version(version, minimum, maximum):
        raise UnsupportedContractVersionError(
            f"Unsupported escrow contract schema version {version!r}; "
            f"supported range is {minimum}-{maximum}"
        )
    return version


def check_contract_version(
    get_version: Callable[[], object],
    minimum: int = SUPPORTED_CONTRACT_SCHEMA_MIN,
    maximum: int = SUPPORTED_CONTRACT_SCHEMA_MAX,
) -> int:
    """Read get_version() and refuse unsupported contracts."""
    return assert_supported_contract_version(get_version(), minimum, maximum)
