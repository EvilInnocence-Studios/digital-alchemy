"""Canonical RH Y-Up Meters <-> Poser RH Y-Up Poser Native Units (PNU).

Standard Poser Native Unit: 1 PNU = 103.2 inches = 2.62128 meters.
Both Canonical IR and Poser are Right-Handed Y-Up, so handedness and polygon
winding are preserved natively with zero reversal.
"""

from __future__ import annotations

import math
from typing import Sequence, Tuple

DEFAULT_METERS_PER_PNU = 2.62128


def meters_to_pnu(value: float, meters_per_pnu: float = DEFAULT_METERS_PER_PNU) -> float:
    return float(value) / float(meters_per_pnu)


def pnu_to_meters(value: float, meters_per_pnu: float = DEFAULT_METERS_PER_PNU) -> float:
    return float(value) * float(meters_per_pnu)


def to_poser_pos(
    p: Sequence[float], meters_per_pnu: float = DEFAULT_METERS_PER_PNU
) -> Tuple[float, float, float]:
    s = 1.0 / float(meters_per_pnu)
    return (float(p[0]) * s, float(p[1]) * s, float(p[2]) * s)


def from_poser_pos(
    p: Sequence[float], meters_per_pnu: float = DEFAULT_METERS_PER_PNU
) -> Tuple[float, float, float]:
    s = float(meters_per_pnu)
    return (float(p[0]) * s, float(p[1]) * s, float(p[2]) * s)


def quat_xyzw_to_euler_xyz_deg(q: Sequence[float]) -> Tuple[float, float, float]:
    """Converts a canonical unit quaternion `[x, y, z, w]` to Poser XYZ Euler degrees."""
    x, y, z, w = float(q[0]), float(q[1]), float(q[2]), float(q[3])
    sinr_cosp = 2.0 * (w * x + y * z)
    cosr_cosp = 1.0 - 2.0 * (x * x + y * y)
    rx = math.atan2(sinr_cosp, cosr_cosp)

    sinp = max(-1.0, min(1.0, 2.0 * (w * y - z * x)))
    ry = math.asin(sinp)

    siny_cosp = 2.0 * (w * z + x * y)
    cosy_cosp = 1.0 - 2.0 * (y * y + z * z)
    rz = math.atan2(siny_cosp, cosy_cosp)

    return (math.degrees(rx), math.degrees(ry), math.degrees(rz))
