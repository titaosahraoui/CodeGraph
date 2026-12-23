const MARKER_COLORS = [
  { key: "call", color: "var(--edge-call)" },
  { key: "render", color: "var(--edge-render)" },
  { key: "instantiate", color: "var(--edge-instantiate)" },
  { key: "dispatch", color: "var(--edge-dispatch)" },
  { key: "wire", color: "var(--edge-wire)" },
  { key: "typeRef", color: "var(--edge-typeRef)" },
  { key: "back", color: "var(--back-edge)" },
  { key: "import-value", color: "var(--import-value)" },
] as const;

/** Shared SVG `<marker>` definitions matching ADR 0007 / ADR 0008 edge encodings. */
export function EdgeMarkerDefs() {
  return (
    <svg className="edge-marker-defs" aria-hidden="true" width={0} height={0}>
      <defs>
        {MARKER_COLORS.map(({ key, color }) => (
          <g key={key}>
            <marker
              id={`cg-end-filledTriangle-${key}`}
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 0 1 L 10 5 L 0 9 z" fill={color} />
            </marker>
            <marker
              id={`cg-end-hollowTriangle-${key}`}
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="8"
              markerHeight="8"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 1 1 L 9 5 L 1 9 z" fill="var(--bg)" stroke={color} strokeWidth="1.25" />
            </marker>
            <marker
              id={`cg-end-openChevron-${key}`}
              viewBox="0 0 10 10"
              refX="8.5"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path
                d="M 1.5 1.5 L 8.5 5 L 1.5 8.5"
                fill="none"
                stroke={color}
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </marker>
            <marker
              id={`cg-start-hollowDiamond-${key}`}
              viewBox="0 0 12 10"
              refX="2"
              refY="5"
              markerWidth="8"
              markerHeight="7"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <path d="M 1 5 L 6 1.5 L 11 5 L 6 8.5 z" fill="var(--bg)" stroke={color} strokeWidth="1.35" />
            </marker>
            <marker
              id={`cg-start-hollowCircle-${key}`}
              viewBox="0 0 10 10"
              refX="2"
              refY="5"
              markerWidth="6.5"
              markerHeight="6.5"
              markerUnits="strokeWidth"
              orient="auto"
            >
              <circle cx="5" cy="5" r="3.4" fill="var(--bg)" stroke={color} strokeWidth="1.35" />
            </marker>
          </g>
        ))}
      </defs>
    </svg>
  );
}
