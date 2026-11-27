import { useEffect, useRef, useState } from "react";
import type { ExportFormat } from "../../types/daemon";

interface ExportMenuProps {
  disabled: boolean;
  onExport: (format: ExportFormat) => void;
  onSaveGraphJson: () => void;
}

export function ExportMenu({
  disabled,
  onExport,
  onSaveGraphJson,
}: ExportMenuProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDocClick = (ev: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(ev.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") setOpen(false);
    };
    window.addEventListener("click", onDocClick);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("click", onDocClick);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const triggerExport = (fmt: ExportFormat) => {
    setOpen(false);
    onExport(fmt);
  };

  return (
    <div className="dropdown" ref={rootRef}>
      <button
        type="button"
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
      >
        <span>Export</span>
        <svg
          width="11"
          height="11"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.8"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M4 6l4 4 4-4" />
        </svg>
      </button>
      {open && (
        <div className="dropdown-menu" role="menu">
          <div className="dropdown-heading">3D Scene</div>
          <button
            type="button"
            className="dropdown-item"
            role="menuitem"
            onClick={() => triggerExport("glb")}
          >
            <span className="di-title">glTF Binary (.glb)</span>
            <span className="di-sub">Web, Godot &amp; general PBR</span>
          </button>
          <button
            type="button"
            className="dropdown-item"
            role="menuitem"
            onClick={() => triggerExport("duf")}
          >
            <span className="di-title">Daz Studio (.duf)</span>
            <span className="di-sub">Native DSON · cm · SubD &amp; instances</span>
          </button>
          <button
            type="button"
            className="dropdown-item"
            role="menuitem"
            onClick={() => triggerExport("usda")}
          >
            <span className="di-title">OpenUSD (.usda)</span>
            <span className="di-sub">Blender, Houdini, Unreal &amp; Maya</span>
          </button>
          <button
            type="button"
            className="dropdown-item"
            role="menuitem"
            onClick={() => triggerExport("obj")}
          >
            <span className="di-title">Wavefront OBJ (.obj)</span>
            <span className="di-sub">Poser &amp; universal quads</span>
          </button>
          <div className="dropdown-divider" />
          <div className="dropdown-heading">Project</div>
          <button
            type="button"
            className="dropdown-item"
            role="menuitem"
            onClick={() => {
              setOpen(false);
              onSaveGraphJson();
            }}
          >
            <span className="di-title">Save Graph (.dagraph.json)</span>
            <span className="di-sub">Download reusable node preset</span>
          </button>
        </div>
      )}
    </div>
  );
}
