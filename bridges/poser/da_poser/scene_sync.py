"""Non-destructive Scene IR -> Poser scene synchronization with PNU scaling and SuperFly materials."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from .basis import DEFAULT_METERS_PER_PNU, meters_to_pnu


def _scale_obj_meters_to_pnu(src_obj_path: Path, dst_obj_path: Path, meters_per_pnu: float) -> None:
    """Rewrites vertex coordinates in an exported canonical-meter OBJ into exact Poser Native Units."""
    scale = 1.0 / float(meters_per_pnu)
    out_lines = []
    for line in src_obj_path.read_text(encoding="utf-8").splitlines():
        if line.startswith("v "):
            parts = line.split()
            if len(parts) >= 4:
                x = float(parts[1]) * scale
                y = float(parts[2]) * scale
                z = float(parts[3]) * scale
                out_lines.append(f"v {x:.6f} {y:.6f} {z:.6f}")
                continue
        out_lines.append(line)
    dst_obj_path.write_text("\n".join(out_lines) + "\n", encoding="utf-8")


def _configure_superfly_material(poser_mat: Any, mat_def: dict[str, Any]) -> None:
    """Configures a Poser SuperFly PhysicalSurface root shader from canonical PBR MaterialDef."""
    tree = poser_mat.ShaderTree()
    if tree is None:
        return
    # Look for PhysicalSurface node (SuperFly PBR) or fall back to PoserSurface.
    root = tree.NodeByInternalName("PhysicalSurface") or tree.NodeByInternalName("PoserSurface")
    if root is None:
        return
    base = mat_def.get("base_color", [0.8, 0.8, 0.8, 1.0])
    color_inp = root.InputByInternalName("Color") or root.InputByInternalName("Diffuse_Color")
    if color_inp is not None:
        color_inp.SetColor(float(base[0]), float(base[1]), float(base[2]))
    rough_inp = root.InputByInternalName("Roughness")
    if rough_inp is not None:
        rough_inp.SetFloat(float(mat_def.get("roughness", 0.7)))
    metal_inp = root.InputByInternalName("Metallic")
    if metal_inp is not None:
        metal_inp.SetFloat(float(mat_def.get("metallic", 0.0)))
    tree.UpdatePreview()


def sync_obj_into_poser(
    graph_id: str,
    obj_path: str,
    materials_by_slot: dict[str, dict[str, Any]],
    meters_per_pnu: float = DEFAULT_METERS_PER_PNU,
) -> Any:
    """Imports generated OBJ geometry into Poser under a managed grouping prop,
    replacing only previous DA props for `graph_id`."""
    import poser

    scene = poser.Scene()
    group_name = f"DA_{graph_id}"

    # Remove previously generated prop(s) for this graph non-destructively.
    for actor in list(scene.Actors()):
        if actor.Name() == group_name or actor.Name().startswith(f"{group_name}_"):
            try:
                scene.SelectActor(actor)
                scene.DeleteCurrentProp()
            except Exception:
                pass

    src = Path(obj_path)
    pnu_obj = src.with_name(f"{src.stem}_pnu.obj")
    _scale_obj_meters_to_pnu(src, pnu_obj, meters_per_pnu)

    # Import with exact PNU scale (no auto-centering or percentage rescaling).
    imex = scene.ImExporter()
    options = imex.ImportOptions("obj", None)
    if options is not None:
        options[poser.kImOptCodeCENTERED] = 0
        options[poser.kImOptCodePLACEONFLOOR] = 0
        options[poser.kImOptCodePERCENTFIGSIZE] = 0
        options[poser.kImOptCodeWELDIDENTICAL] = 0
    imex.Import("obj", "File Format Wavefront", str(pnu_obj), options)

    prop = scene.CurrentActor()
    if prop is not None:
        prop.SetName(group_name)
        for mat in prop.Materials() or []:
            mat_def = materials_by_slot.get(mat.Name())
            if mat_def is not None:
                _configure_superfly_material(mat, mat_def)

    scene.DrawAll()
    return prop


__all__ = ["meters_to_pnu", "sync_obj_into_poser"]
