"""Canonical RH Y-Up Meters <-> Blender RH Z-Up Meters basis conversions.

Canonical -> Blender is a pure +90 degree rotation around X:
  position (x, y, z) -> (x, -z, y)
  normal   (x, y, z) -> (x, -z, y)
  quat XYZW (qx, qy, qz, qw) -> Blender WXYZ (qw, qx, -qz, qy)
  scale    (sx, sy, sz) -> (sx, sz, sy)
Right-handedness is preserved so polygon winding requires no reversal.
"""

from __future__ import annotations

from typing import Sequence, Tuple


def to_blender_pos(p: Sequence[float]) -> Tuple[float, float, float]:
    return (float(p[0]), -float(p[2]), float(p[1]))


def from_blender_pos(p: Sequence[float]) -> Tuple[float, float, float]:
    return (float(p[0]), float(p[2]), -float(p[1]))


def to_blender_quat_wxyz(q_xyzw: Sequence[float]) -> Tuple[float, float, float, float]:
    return (float(q_xyzw[3]), float(q_xyzw[0]), -float(q_xyzw[2]), float(q_xyzw[1]))


def to_blender_scale(s: Sequence[float]) -> Tuple[float, float, float]:
    return (float(s[0]), float(s[2]), float(s[1]))
