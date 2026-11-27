"""Blender Host Bridge for Digital Alchemy."""

bl_info = {
    "name": "Digital Alchemy",
    "author": "Digital Alchemy Contributors",
    "version": (0, 1, 0),
    "blender": (3, 6, 0),
    "location": "View3D > Sidebar > Digital Alchemy",
    "description": "Execute Digital Alchemy procedural content generation graphs natively inside Blender.",
    "category": "Object",
}

def register():
    from . import ui

    ui.register()


def unregister():
    from . import ui

    ui.unregister()
