import { useMemo, useState } from "react";
import { useEditorStore } from "../../store/useEditorStore";

export const DA_PLUGIN_MIME = "application/x-da-plugin-id";

export function PluginPalette() {
  const plugins = useEditorStore((s) => s.plugins);
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return Object.values(plugins)
      .filter((m) => {
        if (!q) return true;
        return (
          m.name.toLowerCase().includes(q) ||
          m.category.toLowerCase().includes(q) ||
          m.id.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => a.category.localeCompare(b.category) || a.name.localeCompare(b.name));
  }, [plugins, query]);

  return (
    <div>
      <div className="section-title">
        Registered Plugins{" "}
        <span
          style={{
            fontWeight: 400,
            textTransform: "none",
            letterSpacing: 0,
            opacity: 0.75,
          }}
        >
          (drag to canvas)
        </span>
      </div>
      <input
        type="search"
        className="palette-search"
        placeholder="Filter generators..."
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div>
        {filtered.map((m) => (
          <div
            key={m.id}
            className="plugin-card"
            draggable
            title={`Drag onto the canvas to add ${m.name}`}
            onDragStart={(ev) => {
              ev.dataTransfer.setData(DA_PLUGIN_MIME, m.id);
              ev.dataTransfer.effectAllowed = "copy";
            }}
          >
            <div className="pname">{m.name}</div>
            <div className="pmeta">
              <span>{m.category}</span>
              <span>{m.runtime?.kind ?? "builtin"}</span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
