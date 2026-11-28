import type { AssetQueryValue, ParamSpec, ParamValue } from "../../types/schema";

interface InlineParamWidgetProps {
  spec: ParamSpec;
  value: ParamValue;
  onChange: (next: ParamValue) => void;
}

function rgbaToHex(rgba: [number, number, number, number]): string {
  const toByte = (v: number) =>
    Math.max(0, Math.min(255, Math.round(v * 255)))
      .toString(16)
      .padStart(2, "0");
  return `#${toByte(rgba[0])}${toByte(rgba[1])}${toByte(rgba[2])}`;
}

function hexToRgba(hex: string, alpha: number): [number, number, number, number] {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  return [r, g, b, alpha];
}

const stop = (ev: React.SyntheticEvent) => {
  ev.stopPropagation();
};

/** Compact ComfyUI-style inline input widget rendered directly inside a node card. */
export function InlineParamWidget({ spec, value, onChange }: InlineParamWidgetProps) {
  switch (spec.type) {
    case "bool":
      return (
        <label
          className="da-inline-bool nodrag nopan nowheel"
          onPointerDown={stop}
          onClick={stop}
        >
          <input
            type="checkbox"
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
          />
          <span>{Boolean(value) ? "on" : "off"}</span>
        </label>
      );

    case "enum":
      return (
        <select
          className="da-inline-input nodrag nopan nowheel"
          value={String(value)}
          onPointerDown={stop}
          onMouseDown={stop}
          onChange={(e) => onChange(e.target.value)}
        >
          {(spec.options ?? []).map((opt) => (
            <option key={opt} value={opt}>
              {opt}
            </option>
          ))}
        </select>
      );

    case "float":
    case "int":
    case "seed": {
      const numVal = typeof value === "number" ? value : Number(spec.default) || 0;
      const step = spec.step ?? (spec.type === "int" || spec.type === "seed" ? 1 : 0.1);
      const parseNum = (raw: string) => {
        const parsed = spec.type === "float" ? parseFloat(raw) : parseInt(raw, 10);
        return Number.isNaN(parsed) ? numVal : parsed;
      };
      return (
        <input
          type="number"
          className="da-inline-input num nodrag nopan nowheel"
          min={spec.min ?? undefined}
          max={spec.max ?? undefined}
          step={step}
          value={numVal}
          onPointerDown={stop}
          onMouseDown={stop}
          onChange={(e) => onChange(parseNum(e.target.value))}
        />
      );
    }

    case "vec2":
    case "vec3": {
      const len = spec.type === "vec2" ? 2 : 3;
      const arr = Array.isArray(value)
        ? (value as number[]).slice(0, len)
        : new Array<number>(len).fill(0);
      return (
        <div
          className="da-inline-vec nodrag nopan nowheel"
          onPointerDown={stop}
          onMouseDown={stop}
        >
          {arr.map((comp, idx) => (
            <input
              key={idx}
              type="number"
              className="da-inline-input num"
              step={spec.step ?? 0.1}
              value={comp}
              onChange={(e) => {
                const next = [...arr];
                next[idx] = parseFloat(e.target.value) || 0;
                onChange(
                  len === 2
                    ? ([next[0], next[1]] as [number, number])
                    : ([next[0], next[1], next[2]] as [number, number, number]),
                );
              }}
            />
          ))}
        </div>
      );
    }

    case "color_rgba": {
      const rgba: [number, number, number, number] =
        Array.isArray(value) && value.length === 4
          ? (value as [number, number, number, number])
          : [0.8, 0.8, 0.8, 1];
      return (
        <input
          type="color"
          className="da-inline-color nodrag nopan nowheel"
          value={rgbaToHex(rgba)}
          onPointerDown={stop}
          onMouseDown={stop}
          onChange={(e) => onChange(hexToRgba(e.target.value, rgba[3]))}
        />
      );
    }

    case "asset_query": {
      const aq =
        value && typeof value === "object" && !Array.isArray(value)
          ? (value as AssetQueryValue)
          : { tags: [] };
      return (
        <input
          type="text"
          className="da-inline-input nodrag nopan nowheel"
          placeholder="tag1, tag2"
          value={(aq.tags ?? []).join(", ")}
          onPointerDown={stop}
          onMouseDown={stop}
          onChange={(e) =>
            onChange({
              ...aq,
              tags: e.target.value
                .split(",")
                .map((t) => t.trim())
                .filter(Boolean),
            })
          }
        />
      );
    }

    default:
      return (
        <input
          type="text"
          className="da-inline-input nodrag nopan nowheel"
          value={typeof value === "string" ? value : JSON.stringify(value ?? "")}
          onPointerDown={stop}
          onMouseDown={stop}
          onChange={(e) => onChange(e.target.value)}
        />
      );
  }
}
