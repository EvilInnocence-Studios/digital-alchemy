"""Version-independent Python ctypes wrapper around libda_ffi (C ABI v1).

Works across every Blender/Poser Python 3.x minor version without linking CPython.
"""

from __future__ import annotations

import ctypes
import json
import os
import platform
from pathlib import Path
from typing import Any, Callable, Optional


class DaSliceView(ctypes.Structure):
    _fields_ = [
        ("ptr", ctypes.c_void_p),
        ("len", ctypes.c_size_t),
        ("stride", ctypes.c_size_t),
    ]


class DaBytes(ctypes.Structure):
    _fields_ = [
        ("ptr", ctypes.POINTER(ctypes.c_uint8)),
        ("len", ctypes.c_size_t),
    ]


PROGRESS_CB_TYPE = ctypes.CFUNCTYPE(None, ctypes.c_float, ctypes.c_char_p, ctypes.c_void_p)


def _default_lib_filename() -> str:
    sys_name = platform.system()
    if sys_name == "Windows":
        return "da_ffi.dll"
    if sys_name == "Darwin":
        return "libda_ffi.dylib"
    return "libda_ffi.so"


def locate_library(explicit_path: Optional[str] = None) -> Path:
    """Finds da_ffi shared library from explicit path, env var, addon dir, or repo target/."""
    if explicit_path:
        p = Path(explicit_path)
        if p.exists():
            return p
    env_path = os.environ.get("DA_FFI_LIB")
    if env_path and Path(env_path).exists():
        return Path(env_path)

    fname = _default_lib_filename()
    here = Path(__file__).resolve().parent
    candidates = [
        here / "bin" / fname,
        here / fname,
        here.parents[2] / "dist" / fname,
        here.parents[2] / "target" / "release" / fname,
        here.parents[2] / "target" / "debug" / fname,
    ]
    for c in candidates:
        if c.exists():
            return c
    raise FileNotFoundError(
        f"Could not locate '{fname}'. Run setup.bat (Windows) or scripts/setup.sh first."
    )


def locate_plugin_dir(explicit_dir: Optional[str] = None) -> Optional[Path]:
    """Finds bundled WASM plugins automatically if no explicit directory is given."""
    if explicit_dir:
        p = Path(explicit_dir)
        return p if p.is_dir() else None
    here = Path(__file__).resolve().parent
    candidates = [
        here / "plugins",
        here.parents[2] / "dist" / "plugins",
        here.parents[2] / "target" / "wasm-plugins",
    ]
    for c in candidates:
        if c.is_dir():
            return c
    return None


class DaFfiError(RuntimeError):
    pass


class DaExecResult:
    """Managed execution result handle providing zero-copy typed slice reads."""

    def __init__(self, lib: ctypes.CDLL, handle: ctypes.c_void_p):
        self._lib = lib
        self._handle = handle
        self._manifest: Optional[dict[str, Any]] = None

    def close(self) -> None:
        if self._handle:
            self._lib.da_result_free(self._handle)
            self._handle = None

    def __enter__(self) -> "DaExecResult":
        return self

    def __exit__(self, *_args: Any) -> None:
        self.close()

    def __del__(self) -> None:
        self.close()

    @property
    def manifest(self) -> dict[str, Any]:
        if self._manifest is None:
            raw = self._lib.da_result_scene_manifest_json(self._handle)
            if not raw:
                raise DaFfiError(_read_last_error(self._lib))
            try:
                self._manifest = json.loads(ctypes.string_at(raw).decode("utf-8"))
            finally:
                self._lib.da_string_free(raw)
        return self._manifest

    def _read_f32_tuples(self, view: DaSliceView, width: int) -> list[tuple[float, ...]]:
        if not view.ptr or view.len == 0:
            return []
        total = view.len * width
        arr = (ctypes.c_float * total).from_address(view.ptr)
        return [tuple(arr[i * width : (i + 1) * width]) for i in range(view.len)]

    def _read_u32_list(self, view: DaSliceView) -> list[int]:
        if not view.ptr or view.len == 0:
            return []
        arr = (ctypes.c_uint32 * view.len).from_address(view.ptr)
        return list(arr)

    def _read_f32_list(self, view: DaSliceView) -> list[float]:
        if not view.ptr or view.len == 0:
            return []
        arr = (ctypes.c_float * view.len).from_address(view.ptr)
        return list(arr)

    def mesh_positions(self, mesh_idx: int) -> list[tuple[float, float, float]]:
        return self._read_f32_tuples(self._lib.da_result_mesh_positions(self._handle, mesh_idx), 3)

    def mesh_normals(self, mesh_idx: int) -> list[tuple[float, float, float]]:
        return self._read_f32_tuples(self._lib.da_result_mesh_normals(self._handle, mesh_idx), 3)

    def mesh_face_counts(self, mesh_idx: int) -> list[int]:
        return self._read_u32_list(self._lib.da_result_mesh_face_counts(self._handle, mesh_idx))

    def mesh_face_indices(self, mesh_idx: int) -> list[int]:
        return self._read_u32_list(self._lib.da_result_mesh_face_indices(self._handle, mesh_idx))

    def mesh_face_materials(self, mesh_idx: int) -> list[int]:
        return self._read_u32_list(self._lib.da_result_mesh_face_materials(self._handle, mesh_idx))

    def mesh_uvs(self, mesh_idx: int, uv_set_idx: int = 0) -> list[tuple[float, float]]:
        return self._read_f32_tuples(
            self._lib.da_result_mesh_uvs(self._handle, mesh_idx, uv_set_idx), 2
        )

    def mesh_vertex_colors(
        self, mesh_idx: int, channel_idx: int = 0
    ) -> list[tuple[float, float, float, float]]:
        return self._read_f32_tuples(
            self._lib.da_result_mesh_vertex_colors(self._handle, mesh_idx, channel_idx), 4
        )

    def heightfield_heights(self, hf_idx: int) -> list[float]:
        return self._read_f32_list(self._lib.da_result_heightfield_heights(self._handle, hf_idx))

    def instance_translations(self, batch_idx: int) -> list[tuple[float, float, float]]:
        return self._read_f32_tuples(
            self._lib.da_result_instance_translations(self._handle, batch_idx), 3
        )

    def instance_rotations(self, batch_idx: int) -> list[tuple[float, float, float, float]]:
        return self._read_f32_tuples(
            self._lib.da_result_instance_rotations(self._handle, batch_idx), 4
        )

    def instance_scales(self, batch_idx: int) -> list[tuple[float, float, float]]:
        return self._read_f32_tuples(
            self._lib.da_result_instance_scales(self._handle, batch_idx), 3
        )

    def export_glb(self) -> bytes:
        buf = self._lib.da_result_export_glb(self._handle)
        if not buf.ptr or buf.len == 0:
            raise DaFfiError(_read_last_error(self._lib))
        try:
            return ctypes.string_at(buf.ptr, buf.len)
        finally:
            self._lib.da_bytes_free(buf)


def _read_last_error(lib: ctypes.CDLL) -> str:
    raw = lib.da_last_error()
    return raw.decode("utf-8", errors="replace") if raw else "Unknown DA FFI error"


class DaEngineClient:
    """High-level Python client managing a native DaEngineHandle."""

    def __init__(
        self,
        library_path: Optional[str] = None,
        plugin_dir: Optional[str] = None,
    ):
        path = locate_library(library_path)
        self._lib = ctypes.CDLL(str(path))
        self._bind_signatures()
        abi = self._lib.da_abi_version()
        if abi != 1:
            raise DaFfiError(f"Unsupported da_ffi ABI version {abi}; expected 1")
        resolved_plugins = locate_plugin_dir(plugin_dir)
        plugin_dir_bytes = str(resolved_plugins).encode("utf-8") if resolved_plugins else None
        self._handle = self._lib.da_engine_create(plugin_dir_bytes, None)
        if not self._handle:
            raise DaFfiError(_read_last_error(self._lib))

    def _bind_signatures(self) -> None:
        lib = self._lib
        c_void_p = ctypes.c_void_p
        c_char_p = ctypes.c_char_p
        c_u32 = ctypes.c_uint32
        c_u8 = ctypes.c_uint8

        lib.da_abi_version.restype = c_u32
        lib.da_last_error.restype = c_char_p

        lib.da_engine_create.argtypes = [c_char_p, c_char_p]
        lib.da_engine_create.restype = c_void_p
        lib.da_engine_destroy.argtypes = [c_void_p]

        lib.da_list_plugins_json.argtypes = [c_void_p]
        lib.da_list_plugins_json.restype = c_void_p
        lib.da_get_plugin_manifest_json.argtypes = [c_void_p, c_char_p]
        lib.da_get_plugin_manifest_json.restype = c_void_p
        lib.da_validate_graph_json.argtypes = [c_void_p, c_char_p]
        lib.da_validate_graph_json.restype = c_void_p

        lib.da_cancel_all.argtypes = [c_void_p]
        lib.da_execute_graph_json.argtypes = [
            c_void_p,
            c_char_p,
            c_char_p,
            c_u8,
            PROGRESS_CB_TYPE,
            c_void_p,
        ]
        lib.da_execute_graph_json.restype = c_void_p

        lib.da_result_scene_manifest_json.argtypes = [c_void_p]
        lib.da_result_scene_manifest_json.restype = c_void_p

        for fn_name in (
            "da_result_mesh_positions",
            "da_result_mesh_normals",
            "da_result_mesh_face_counts",
            "da_result_mesh_face_indices",
            "da_result_mesh_face_materials",
            "da_result_heightfield_heights",
            "da_result_instance_translations",
            "da_result_instance_rotations",
            "da_result_instance_scales",
        ):
            fn = getattr(lib, fn_name)
            fn.argtypes = [c_void_p, c_u32]
            fn.restype = DaSliceView

        for fn_name in ("da_result_mesh_uvs", "da_result_mesh_vertex_colors"):
            fn = getattr(lib, fn_name)
            fn.argtypes = [c_void_p, c_u32, c_u32]
            fn.restype = DaSliceView

        lib.da_result_export_glb.argtypes = [c_void_p]
        lib.da_result_export_glb.restype = DaBytes
        lib.da_result_export_obj.argtypes = [c_void_p]
        lib.da_result_export_obj.restype = c_void_p

        lib.da_result_free.argtypes = [c_void_p]
        lib.da_string_free.argtypes = [c_void_p]
        lib.da_bytes_free.argtypes = [DaBytes]

    def close(self) -> None:
        if getattr(self, "_handle", None):
            self._lib.da_engine_destroy(self._handle)
            self._handle = None

    def __enter__(self) -> "DaEngineClient":
        return self

    def __exit__(self, *_args: Any) -> None:
        self.close()

    def __del__(self) -> None:
        self.close()

    def list_plugins(self) -> dict[str, Any]:
        raw = self._lib.da_list_plugins_json(self._handle)
        if not raw:
            raise DaFfiError(_read_last_error(self._lib))
        try:
            return json.loads(ctypes.string_at(raw).decode("utf-8"))
        finally:
            self._lib.da_string_free(raw)

    def validate_graph(self, graph: dict[str, Any]) -> list[dict[str, Any]]:
        payload = json.dumps(graph).encode("utf-8")
        raw = self._lib.da_validate_graph_json(self._handle, payload)
        if not raw:
            raise DaFfiError(_read_last_error(self._lib))
        try:
            return json.loads(ctypes.string_at(raw).decode("utf-8"))
        finally:
            self._lib.da_string_free(raw)

    def execute_graph(
        self,
        graph: dict[str, Any],
        host_inputs: Optional[dict[str, Any]] = None,
        lod: int = 0,
        progress_cb: Optional[Callable[[float, str], None]] = None,
    ) -> DaExecResult:
        graph_bytes = json.dumps(graph).encode("utf-8")
        inputs_bytes = json.dumps(host_inputs).encode("utf-8") if host_inputs else None

        if progress_cb is not None:
            c_cb = PROGRESS_CB_TYPE(
                lambda frac, stage, _ud: progress_cb(
                    float(frac), stage.decode("utf-8", errors="replace") if stage else ""
                )
            )
        else:
            c_cb = PROGRESS_CB_TYPE(0)

        res_handle = self._lib.da_execute_graph_json(
            self._handle, graph_bytes, inputs_bytes, lod, c_cb, None
        )
        if not res_handle:
            raise DaFfiError(_read_last_error(self._lib))
        return DaExecResult(self._lib, res_handle)
