"""Root-confined, read-only local filesystem connector."""

from __future__ import annotations

import errno
import os
from pathlib import Path
import stat
from typing import Any

from .model import ConnectorError, OperationDenied


_DIRECTORY_OPEN_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
_FILE_OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK


def _close_quietly(descriptor: int) -> None:
    try:
        os.close(descriptor)
    except OSError:
        pass


class FilesystemConnector:
    kind = "filesystem"

    def __init__(self, config: dict[str, Any]):
        root = config.get("root")
        max_bytes = config.get("max_bytes", 65536)
        if not isinstance(root, str) or not root or not Path(root).is_absolute():
            raise ValueError("filesystem root must be an absolute path")
        if isinstance(max_bytes, bool) or not isinstance(max_bytes, int):
            raise ValueError("filesystem max_bytes must be an integer")
        if not 1 <= max_bytes <= 1024 * 1024:
            raise ValueError("filesystem max_bytes must be between 1 and 1048576")
        # ConnectorService canonicalizes the root at configuration time. Keep
        # the stored path lexical here: resolving it again at operation time
        # could follow a root symlink installed after configuration.
        self.root = Path(root)
        self.max_bytes = max_bytes

    def _open_root(self) -> int:
        """Pin the configured directory without following any path symlink."""
        descriptor = -1
        try:
            descriptor = os.open(self.root.anchor, _DIRECTORY_OPEN_FLAGS)
            for component in self.root.parts[1:]:
                next_descriptor = os.open(
                    component, _DIRECTORY_OPEN_FLAGS, dir_fd=descriptor
                )
                _close_quietly(descriptor)
                descriptor = next_descriptor
            return descriptor
        except ConnectorError:
            _close_quietly(descriptor)
            raise
        except FileNotFoundError:
            _close_quietly(descriptor)
            raise ConnectorError(
                "root_not_found", "Configured filesystem root does not exist"
            ) from None
        except (NotADirectoryError, IsADirectoryError):
            _close_quietly(descriptor)
            raise ConnectorError(
                "root_not_directory", "Configured filesystem root is not a directory"
            ) from None
        except PermissionError:
            _close_quietly(descriptor)
            raise ConnectorError(
                "root_unreadable", "Configured filesystem root is not readable"
            ) from None
        except OSError as error:
            _close_quietly(descriptor)
            raise ConnectorError(
                "root_unavailable", f"Cannot open filesystem root safely: {error.strerror}"
            ) from None

    def probe(self) -> str:
        descriptor = self._open_root()
        try:
            if not stat.S_ISDIR(os.fstat(descriptor).st_mode):
                raise ConnectorError(
                    "root_not_directory", "Configured filesystem root is not a directory"
                )
            if not os.access(".", os.R_OK | os.X_OK, dir_fd=descriptor):
                raise ConnectorError(
                    "root_unreadable", "Configured filesystem root is not readable"
                )
        except ConnectorError:
            raise
        except OSError as error:
            raise ConnectorError(
                "root_unavailable", f"Cannot inspect filesystem root: {error.strerror}"
            ) from None
        finally:
            _close_quietly(descriptor)
        return "Filesystem root is accessible"

    @staticmethod
    def _read_path_parts(relative: Any) -> tuple[tuple[str, ...], str]:
        if not isinstance(relative, str) or not relative:
            raise ConnectorError("invalid_path", "read_text requires a non-empty relative path")
        if "\0" in relative:
            raise ConnectorError("invalid_path", "read_text path contains a null byte")
        supplied = Path(relative)
        if supplied.is_absolute() or ".." in supplied.parts:
            raise OperationDenied("path_outside_root", "Path escapes this connector's root")
        return supplied.parts, supplied.as_posix()

    def _open_read_descriptor(self, parts: tuple[str, ...]) -> int:
        """Open a leaf relative to the pinned root; never follow a symlink."""
        directories: list[int] = []
        try:
            directory_descriptor = self._open_root()
            directories.append(directory_descriptor)
            for component in parts[:-1]:
                directory_descriptor = os.open(
                    component, _DIRECTORY_OPEN_FLAGS, dir_fd=directory_descriptor
                )
                directories.append(directory_descriptor)
            leaf = parts[-1] if parts else "."
            # O_NONBLOCK prevents a raced FIFO from blocking before fstat can
            # reject it. It has no effect on regular-file reads.
            return os.open(leaf, _FILE_OPEN_FLAGS, dir_fd=directory_descriptor)
        finally:
            for directory_descriptor in reversed(directories):
                _close_quietly(directory_descriptor)

    def _raise_symlink_failure(self, parts: tuple[str, ...], display_path: str) -> None:
        # This lookup classifies an already-failed O_NOFOLLOW open only. Its
        # result is never used to authorize or perform a read.
        try:
            (self.root / Path(*parts)).resolve(strict=True)
        except RuntimeError:
            raise ConnectorError(
                "path_unavailable", f"Cannot resolve path: symlink loop: {display_path}"
            ) from None
        except OSError:
            pass
        raise OperationDenied(
            "path_outside_root", f"Symbolic links are not followed: {display_path}"
        )

    def execute(self, operation: str, arguments: dict[str, Any]) -> tuple[dict[str, Any], str]:
        if operation != "read_text":
            raise OperationDenied("unsupported_operation", f"Unsupported filesystem operation: {operation}")
        parts, display_path = self._read_path_parts(arguments.get("path"))
        descriptor = -1
        try:
            descriptor = self._open_read_descriptor(parts)
            if not stat.S_ISREG(os.fstat(descriptor).st_mode):
                raise ConnectorError("not_a_file", f"Path is not a regular file: {display_path}")
            chunks: list[bytes] = []
            remaining = self.max_bytes + 1
            while remaining:
                chunk = os.read(descriptor, remaining)
                if not chunk:
                    break
                chunks.append(chunk)
                remaining -= len(chunk)
            payload = b"".join(chunks)
        except ConnectorError:
            raise
        except FileNotFoundError:
            raise ConnectorError("not_found", f"File does not exist: {display_path}") from None
        except (IsADirectoryError, NotADirectoryError):
            raise ConnectorError("not_a_file", f"Path is not a regular file: {display_path}") from None
        except PermissionError:
            raise ConnectorError("os_permission_denied", f"OS denied read access: {display_path}") from None
        except OSError as error:
            if error.errno == errno.ELOOP:
                self._raise_symlink_failure(parts, display_path)
            raise ConnectorError("read_failed", f"Cannot read {display_path}: {error.strerror}") from None
        finally:
            _close_quietly(descriptor)
        if len(payload) > self.max_bytes:
            raise ConnectorError(
                "file_too_large",
                f"File exceeds the {self.max_bytes}-byte connector limit: {display_path}",
            )
        try:
            text = payload.decode("utf-8")
        except UnicodeDecodeError:
            raise ConnectorError("not_utf8", f"File is not valid UTF-8: {display_path}") from None
        result = {"path": display_path, "text": text, "bytes": len(payload)}
        return result, f"Read {len(payload)} UTF-8 bytes from {display_path}"
