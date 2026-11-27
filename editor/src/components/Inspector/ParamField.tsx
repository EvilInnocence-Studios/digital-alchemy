import type { AssetQueryValue, ParamSpec, ParamValue } from "../../types/schema";

interface ParamFieldProps {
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

export function ParamField({ spec, value, onChange }: ParamFieldProps) {
  const label = spec.label + (spec.unit ? ` (${spec.unit})` : "");

  const renderInput = () => {
    switch (spec.type) {
      case "bool":
        return (
          <input
            type="checkbox"
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
          />
        );

      case "enum":
        return (
          <select
            value={String(value)}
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
        const hasRange =
          spec.min !== undefined &&
          spec.min !== null &&
          spec.max !== undefined &&
          spec.max !== null;
        const step = spec.step ?? (spec.type === "int" || spec.type === "seed" ? 1 : 0.1);
        const parseNum = (raw: string) => {
          const parsed = spec.type === "float" ? parseFloat(raw) : parseInt(raw, 10);
          return Number.isNaN(parsed) ? numVal : parsed;
        };

        if (hasRange && spec.type !== "seed") {
          return (
            <div className="param-slider-wrap">
              <input
                type="range"
                min={spec.min!}
                max={spec.max!}
                step={step}
                value={numVal}
                onChange={(e) => onChange(parseNum(e.target.value))}
              />
              <input
                type="number"
                min={spec.min!}
                max={spec.max!}
                step={step}
                value={numVal}
                onChange={(e) => onChange(parseNum(e.target.value))}
              />
            </div>
          );
        }
        return (
          <input
            type="number"
            min={spec.min ?? undefined}
            max={spec.max ?? undefined}
            step={step}
            value={numVal}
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
          <div className="param-vec-wrap">
            {arr.map((comp, idx) => (
              <input
                key={idx}
                type="number"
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
          <div className="param-slider-wrap">
            <input
              type="color"
              value={rgbaToHex(rgba)}
              onChange={(e) => onChange(hexToRgba(e.target.value, rgba[3]))}
              style={{ width: 38, padding: 1, height: 26 }}
            />
            <input
              type="number"
              min={0}
              max={1}
              step={0.05}
              value={rgba[3]}
              title="Alpha"
              onChange={(e) =>
                onChange([
                  rgba[0],
                  rgba[1],
                  rgba[2],
                  Math.max(0, Math.min(1, parseFloat(e.target.value) || 0)),
                ])
              }
            />
          </div>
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
            placeholder="tag1, tag2"
            value={(aq.tags ?? []).join(", ")}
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
            value={typeof value === "string" ? value : JSON.stringify(value ?? "")}
            onChange={(e) => onChange(e.target.value)}
          />
        );
    }
  };

  return (
    <div className="param-row" title={spec.description ?? undefined}>
      <label>{label}</label>
      {renderInput()}
    </div>
  );
}
