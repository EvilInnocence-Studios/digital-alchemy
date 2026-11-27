import type { SeedMode } from "../../types/daemon";

interface SeedControlProps {
  seed: number;
  seedMode: SeedMode;
  onSeedChange: (seed: number) => void;
  onSeedModeChange: (mode: SeedMode) => void;
}

export function SeedControl({
  seed,
  seedMode,
  onSeedChange,
  onSeedModeChange,
}: SeedControlProps) {
  return (
    <div className="seed-group">
      <span className="seed-lbl">Seed</span>
      <input
        id="seedInput"
        type="number"
        aria-label="Seed"
        value={seed}
        onChange={(e) => onSeedChange(parseInt(e.target.value || "0", 10))}
      />
      <div
        className="seed-toggle"
        role="group"
        aria-label="Seed behavior on Generate"
      >
        <button
          type="button"
          className={seedMode === "fixed" ? "active" : ""}
          title="Fixed: keep the same seed when clicking Generate"
          onClick={() => onSeedModeChange("fixed")}
        >
          <svg
            width="13"
            height="13"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <rect x="3" y="7" width="10" height="7" rx="1.5" />
            <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
          </svg>
        </button>
        <button
          type="button"
          className={seedMode === "increment" ? "active" : ""}
          title="Increment: increase seed by +1 when clicking Generate"
          onClick={() => onSeedModeChange("increment")}
        >
          <svg
            width="14"
            height="13"
            viewBox="0 0 18 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="M2 8h6M5 5v6" />
            <path d="M12 5l2-1.5V12.5" />
          </svg>
        </button>
        <button
          type="button"
          className={seedMode === "randomize" ? "active" : ""}
          title="Randomize: pick a new random seed when clicking Generate"
          onClick={() => onSeedModeChange("randomize")}
        >
          <svg
            width="14"
            height="13"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <rect x="2" y="2" width="12" height="12" rx="2" />
            <circle cx="5.5" cy="5.5" r="0.9" fill="currentColor" stroke="none" />
            <circle cx="10.5" cy="5.5" r="0.9" fill="currentColor" stroke="none" />
            <circle cx="8" cy="8" r="0.9" fill="currentColor" stroke="none" />
            <circle cx="5.5" cy="10.5" r="0.9" fill="currentColor" stroke="none" />
            <circle cx="10.5" cy="10.5" r="0.9" fill="currentColor" stroke="none" />
          </svg>
        </button>
      </div>
    </div>
  );
}
