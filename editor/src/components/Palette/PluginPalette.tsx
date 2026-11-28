import { useMemo, useState, type ReactNode } from "react";
import { useEditorStore } from "../../store/useEditorStore";
import {
  buildSubgraphManifest,
  getSubgraphDefinitions,
  isSubgraphGenerator,
  type GeneratorManifest,
} from "../../types/schema";

export const DA_PLUGIN_MIME = "application/x-da-plugin-id";

interface FolderNode {
  name: string;
  path: string;
  children: Map<string, FolderNode>;
  items: GeneratorManifest[];
}

function buildFolderTree(manifests: GeneratorManifest[]): FolderNode {
  const root: FolderNode = { name: "", path: "", children: new Map(), items: [] };
  for (const m of manifests) {
    const segments = (m.category || "Uncategorized")
      .split("/")
      .map((s) => s.trim())
      .filter(Boolean);
    let cursor = root;
    let accPath = "";
    for (const seg of segments) {
      accPath = accPath ? `${accPath}/${seg}` : seg;
      let next = cursor.children.get(seg);
      if (!next) {
        next = { name: seg, path: accPath, children: new Map(), items: [] };
        cursor.children.set(seg, next);
      }
      cursor = next;
    }
    cursor.items.push(m);
  }
  return root;
}

function countItems(folder: FolderNode): number {
  let total = folder.items.length;
  for (const child of folder.children.values()) {
    total += countItems(child);
  }
  return total;
}

export function PluginPalette() {
  const plugins = useEditorStore((s) => s.plugins);
  const graph = useEditorStore((s) => s.graph);
  const [query, setQuery] = useState("");
  // Keep all folders closed by default; searching auto-expands matching folders.
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  const tree = useMemo(() => {
    const q = query.trim().toLowerCase();
    const subgraphs = Object.values(getSubgraphDefinitions(graph)).map((def) =>
      buildSubgraphManifest(def),
    );
    const all = [...Object.values(plugins), ...subgraphs].filter((m) => {
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) ||
        m.category.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q)
      );
    });
    all.sort((a, b) => a.name.localeCompare(b.name));
    return buildFolderTree(all);
  }, [plugins, graph, query]);

  const toggleFolder = (path: string) => {
    setExpanded((prev) => ({ ...prev, [path]: !prev[path] }));
  };

  const renderFolder = (folder: FolderNode, depth: number): ReactNode => {
    const childFolders = Array.from(folder.children.values()).sort((a, b) => {
      // Keep creative generators, utilities, algorithms, and subgraphs cleanly ordered before Testing.
      const order = (name: string) =>
        name === "Architecture"
          ? 0
          : name === "Environment"
            ? 1
            : name === "Utilities"
              ? 2
              : name === "Algorithms"
                ? 3
                : name === "Subgraphs"
                  ? 4
                  : name === "Testing"
                    ? 9
                    : 5;
      return order(a.name) - order(b.name) || a.name.localeCompare(b.name);
    });

    if (depth === 0) {
      return (
        <>
          {childFolders.map((child) => renderFolder(child, 1))}
          {folder.items.map(renderCard)}
        </>
      );
    }

    const isSearching = query.trim().length > 0;
    const isCollapsed = !isSearching && !expanded[folder.path];
    const total = countItems(folder);

    return (
      <div key={folder.path} className="folder-node">
        <button
          type="button"
          className="folder-hdr"
          style={{ paddingLeft: 6 + (depth - 1) * 12 }}
          onClick={() => toggleFolder(folder.path)}
          aria-expanded={!isCollapsed}
        >
          <span className="folder-chevron">{isCollapsed ? "▸" : "▾"}</span>
          <svg
            width="13"
            height="13"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
            className={folder.name === "Subgraphs" ? "folder-icon subgraph" : "folder-icon"}
          >
            <path d="M1.8 4.2A1.2 1.2 0 0 1 3 3h3l1.4 1.6H13a1.2 1.2 0 0 1 1.2 1.2v6a1.2 1.2 0 0 1-1.2 1.2H3A1.2 1.2 0 0 1 1.8 11.8V4.2z" />
          </svg>
          <span className="folder-name">{folder.name}</span>
          <span className="folder-count">{total}</span>
        </button>

        {!isCollapsed && (
          <div className="folder-children">
            {childFolders.map((child) => renderFolder(child, depth + 1))}
            <div style={{ paddingLeft: depth * 10 }}>
              {folder.items.map(renderCard)}
            </div>
          </div>
        )}
      </div>
    );
  };

  const renderCard = (m: GeneratorManifest) => {
    const isSub = isSubgraphGenerator(m.id);
    return (
      <div
        key={m.id}
        className={`plugin-card${isSub ? " subgraph" : ""}`}
        draggable
        title={`Drag onto the canvas to add ${m.name}`}
        onDragStart={(ev) => {
          ev.dataTransfer.setData(DA_PLUGIN_MIME, m.id);
          ev.dataTransfer.effectAllowed = "copy";
        }}
      >
        <div className="pname">{m.name}</div>
        <div className="pmeta">
          <span>{isSub ? "subgraph" : m.runtime?.kind ?? "builtin"}</span>
          <span>
            {(m.inputs?.length ?? 0)} in · {(m.outputs?.length ?? 0)} out
          </span>
        </div>
      </div>
    );
  };

  return (
    <div>
      <div className="section-title">
        Nodes{" "}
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
        placeholder="Filter nodes & folders..."
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div className="folder-tree">{renderFolder(tree, 0)}</div>
    </div>
  );
}
