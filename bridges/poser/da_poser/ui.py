"""Native wxPython dialog for Poser 12/13+ ScriptsMenu."""

from __future__ import annotations

import json
from pathlib import Path

from .basis import DEFAULT_METERS_PER_PNU
from .catalog import scan_poser_props
from .client import DaemonClient
from .scene_sync import sync_obj_into_poser


def show_dialog() -> None:
    import wx

    app = wx.App.Get() or wx.App(False)
    dlg = wx.Dialog(None, title="Digital Alchemy — Poser Bridge", size=(520, 320))
    sizer = wx.BoxSizer(wx.VERTICAL)

    graph_ctrl = wx.TextCtrl(dlg, value="examples/hillside-cottage.dagraph.json")
    props_ctrl = wx.TextCtrl(dlg, value="")
    seed_ctrl = wx.SpinCtrl(dlg, min=0, max=999999, initial=1337)
    pnu_ctrl = wx.TextCtrl(dlg, value=str(DEFAULT_METERS_PER_PNU))

    grid = wx.FlexGridSizer(cols=2, vgap=8, hgap=8)
    grid.AddGrowableCol(1, 1)
    for label, ctrl in (
        ("Graph JSON:", graph_ctrl),
        ("Poser Props Dir:", props_ctrl),
        ("Seed:", seed_ctrl),
        ("Meters per PNU:", pnu_ctrl),
    ):
        grid.Add(wx.StaticText(dlg, label=label), 0, wx.ALIGN_CENTER_VERTICAL)
        grid.Add(ctrl, 1, wx.EXPAND)

    sizer.Add(grid, 1, wx.ALL | wx.EXPAND, 12)
    btns = dlg.CreateButtonSizer(wx.OK | wx.CANCEL)
    sizer.Add(btns, 0, wx.ALL | wx.ALIGN_RIGHT, 10)
    dlg.SetSizer(sizer)

    if dlg.ShowModal() == wx.ID_OK:
        try:
            client = DaemonClient.from_discovery_file()
            graph = json.loads(Path(graph_ctrl.GetValue()).read_text(encoding="utf-8"))
            graph["seed"] = int(seed_ctrl.GetValue())
            catalog = scan_poser_props(props_ctrl.GetValue())
            rec = client.run_job(
                graph,
                export_format="obj",
                host_inputs={"asset_catalogs": {"furniture_catalog": catalog}},
            )
            if rec["status"] != "completed":
                raise RuntimeError(rec.get("error") or rec["status"])
            sync_obj_into_poser(
                graph["graph_id"],
                rec["output_path"],
                {},
                meters_per_pnu=float(pnu_ctrl.GetValue()),
            )
            wx.MessageBox(
                f"Generated '{graph['name']}' into Poser ({rec.get('nodes_executed')} nodes).",
                "Digital Alchemy",
            )
        except Exception as exc:
            wx.MessageBox(f"Digital Alchemy Error: {exc}", "Digital Alchemy", wx.ICON_ERROR)
    dlg.Destroy()
    _ = app
