import { useEffect, useRef, useState } from "react";
import {
  CONDITIONAL_DASH,
  CONDITIONAL_DISPATCH_DASH,
  EDGE_KIND_ORDER,
  EDGE_KIND_TOKENS,
  FAMILY_ORDER,
  FULL_HEURISTIC_OPACITY,
  IMPORT_EDGE_TOKENS,
  SEMANTIC_FAMILIES,
  edgeKindColorVar,
  familyColorVar,
} from "../theme/tokens";
import type { ImportMode } from "../types/graph";

export type LegendVariant = "behavioural" | "structural";

interface LegendPopoverProps {
  variant: LegendVariant;
}

const IMPORT_MODES: readonly ImportMode[] = ["static", "lazy", "mixed"];

function EdgeSwatch({
  stroke,
  width,
  dash,
  roundCap,
  opacity,
  startMarker = "none",
  endMarker = "filledTriangle",
  badge,
}: {
  stroke: string;
  width: number;
  dash?: string;
  roundCap?: boolean;
  opacity?: number;
  startMarker?: "none" | "hollowDiamond" | "hollowCircle";
  endMarker?: "filledTriangle" | "openChevron" | "hollowTriangle";
  badge?: string;
}) {
  return (
    <svg className="legend-swatch" viewBox="0 0 56 14" width={56} height={14} aria-hidden="true">
      <line
        x1={startMarker === "none" ? 3 : 10}
        y1={7}
        x2={45}
        y2={7}
        stroke={stroke}
        strokeWidth={width}
        strokeDasharray={dash}
        strokeLinecap={roundCap ? "round" : undefined}
        opacity={opacity}
      />
      {startMarker === "hollowDiamond" && (
        <polygon points="3,7 7,4 11,7 7,10" fill="var(--bg)" stroke={stroke} strokeWidth={1.3} opacity={opacity} />
      )}
      {startMarker === "hollowCircle" && (
        <circle cx={6.5} cy={7} r={3.2} fill="var(--bg)" stroke={stroke} strokeWidth={1.3} opacity={opacity} />
      )}
      {endMarker === "filledTriangle" && (
        <polygon points="44,3 53,7 44,11" fill={stroke} opacity={opacity} />
      )}
      {endMarker === "hollowTriangle" && (
        <polygon points="44,3 53,7 44,11" fill="var(--bg)" stroke={stroke} strokeWidth={1.25} opacity={opacity} />
      )}
      {endMarker === "openChevron" && (
        <polyline
          points="44,3 52,7 44,11"
          fill="none"
          stroke={stroke}
          strokeWidth={1.5}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={opacity}
        />
      )}
      {badge === "?" && (
        <>
          <circle
            cx={27}
            cy={7}
            r={5}
            fill="var(--bg)"
            stroke="var(--text)"
            strokeWidth={1.1}
            strokeDasharray="1.5 1.5"
          />
          <text x={27} y={10} textAnchor="middle" fontSize="8" fontWeight={700} fill="var(--text)">
            ?
          </text>
        </>
      )}
    </svg>
  );
}

/**
 * Collapsed-by-default `"Legend"` toggle & compact popover placed beside React Flow `<Controls />`.
 * Adapts strictly to `behavioural` (File view / Workflow) or `structural` (Overview / Folder view).
 */
export function LegendPopover({ variant }: LegendPopoverProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
      }
    };
    const onPointer = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onPointer);
    };
  }, [open]);

  return (
    <div className="legend-control" ref={rootRef}>
      <button
        type="button"
        className={["toolbar-button", "legend-toggle", open && "active"].filter(Boolean).join(" ")}
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => setOpen((v) => !v)}
      >
        <span className="codicon codicon-info" aria-hidden="true" />
        <span>Legend</span>
      </button>

      {open && (
        <div
          className="legend-popover"
          role="dialog"
          aria-label={variant === "behavioural" ? "Behavioural graph legend" : "Structural graph legend"}
        >
          {variant === "behavioural" ? <BehaviouralLegend /> : <StructuralLegend />}
        </div>
      )}
    </div>
  );
}

function BehaviouralLegend() {
  return (
    <>
      <section className="legend-section">
        <h3>Edge kinds</h3>
        <ul className="legend-list">
          {EDGE_KIND_ORDER.map((kind) => {
            const token = EDGE_KIND_TOKENS[kind];
            return (
              <li key={kind} className="legend-row">
                <EdgeSwatch
                  stroke={edgeKindColorVar(kind)}
                  width={token.width}
                  dash={token.dash}
                  roundCap={token.roundCap}
                  opacity={token.opacity}
                  startMarker={token.startMarker}
                  endMarker={token.endMarker}
                />
                <span className="legend-name">{token.label}</span>
              </li>
            );
          })}
        </ul>
      </section>

      <section className="legend-section">
        <h3>Edge modifiers</h3>
        <ul className="legend-list">
          <li className="legend-row">
            <EdgeSwatch stroke="var(--text)" width={1.8} dash={CONDITIONAL_DASH} />
            <span className="legend-name">conditional</span>
          </li>
          <li className="legend-row">
            <EdgeSwatch stroke="var(--edge-dispatch)" width={1.8} dash={CONDITIONAL_DISPATCH_DASH} roundCap endMarker="openChevron" />
            <span className="legend-name">conditional dispatch</span>
          </li>
          <li className="legend-row">
            <EdgeSwatch stroke="var(--back-edge)" width={1.8} />
            <span className="legend-name">back-edge ↺ (keeps kind geometry)</span>
          </li>
          <li className="legend-row">
            <EdgeSwatch stroke="var(--edge-call)" width={1.8} opacity={FULL_HEURISTIC_OPACITY} />
            <span className="legend-name">heuristic (all)</span>
          </li>
          <li className="legend-row">
            <EdgeSwatch stroke="var(--edge-call)" width={1.8} badge="?" />
            <span className="legend-name">heuristic (partial)</span>
          </li>
        </ul>
      </section>

      <section className="legend-section">
        <h3>Node markers &amp; shapes</h3>
        <ul className="legend-list">
          <li className="legend-row">
            <span className="legend-marker-box legend-entry">
              <span className="codicon codicon-play entry-marker" aria-hidden="true" />
            </span>
            <span className="legend-name">Entry point (2px ring)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box">
              <span className="heuristic-ring" aria-hidden="true" />
            </span>
            <span className="legend-name">Heuristic archetype</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-ambient" />
            <span className="legend-name">Ambient declaration</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-pill" />
            <span className="legend-name">module init (pill)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-container" />
            <span className="legend-name">Container (class / interface / nested)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-leaf" />
            <span className="legend-name">Leaf callable / value</span>
          </li>
        </ul>
      </section>

      <section className="legend-section">
        <h3>Semantic color families</h3>
        <ul className="legend-list">
          {FAMILY_ORDER.map((family) => {
            const token = SEMANTIC_FAMILIES[family];
            return (
              <li key={family} className="legend-row">
                <span className="legend-family-chip" style={{ background: familyColorVar(family) }} />
                <span className="legend-name">{token.label}</span>
                <span className="legend-detail">{token.symbols}</span>
              </li>
            );
          })}
        </ul>
      </section>
    </>
  );
}

function StructuralLegend() {
  return (
    <>
      <section className="legend-section">
        <h3>Import edges</h3>
        <p className="legend-note">Type-only edges follow the &ldquo;Types&rdquo; toggle (off by default).</p>
        <ul className="legend-list">
          {IMPORT_MODES.map((mode) => {
            const token = IMPORT_EDGE_TOKENS.value;
            return (
              <li key={`val-${mode}`} className="legend-row">
                <EdgeSwatch
                  stroke="var(--import-value)"
                  width={token.width}
                  dash={token.dash[mode]}
                  endMarker={token.endMarker}
                />
                <span className="legend-name">value · {mode}</span>
              </li>
            );
          })}
          {IMPORT_MODES.map((mode) => {
            const token = IMPORT_EDGE_TOKENS.typeOnly;
            return (
              <li key={`type-${mode}`} className="legend-row">
                <EdgeSwatch
                  stroke="var(--edge-typeRef)"
                  width={token.width}
                  dash={token.dash[mode]}
                  roundCap={mode === "lazy"}
                  opacity={token.opacity}
                  endMarker={token.endMarker}
                />
                <span className="legend-name">type-only · {mode}</span>
              </li>
            );
          })}
        </ul>
      </section>

      <section className="legend-section">
        <h3>Node frames &amp; states</h3>
        <ul className="legend-list">
          <li className="legend-row">
            <span className="legend-marker-box legend-entry">
              <span className="codicon codicon-play entry-marker" aria-hidden="true" />
            </span>
            <span className="legend-name">Entry file</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-folder" />
            <span className="legend-name">Folder (dashed frame)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-outside" />
            <span className="legend-name">Outside neighbour (faded)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-ambient" />
            <span className="legend-name">Ambient (.d.ts / .d.mts / .d.cts)</span>
          </li>
          <li className="legend-row">
            <span className="legend-marker-box legend-unreached" />
            <span className="legend-name">not reached (suffix, full opacity)</span>
          </li>
        </ul>
      </section>

      <section className="legend-section">
        <h3>Role color families</h3>
        <ul className="legend-list">
          {FAMILY_ORDER.map((family) => {
            const token = SEMANTIC_FAMILIES[family];
            return (
              <li key={family} className="legend-row">
                <span className="legend-family-chip" style={{ background: familyColorVar(family) }} />
                <span className="legend-name">{token.label}</span>
                <span className="legend-detail">{token.roles}</span>
              </li>
            );
          })}
        </ul>
      </section>
    </>
  );
}
