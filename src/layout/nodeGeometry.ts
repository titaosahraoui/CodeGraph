// Node sizes and handle names, kept apart from ELK so components can be drawn without loading it.

/** Node size used for layout; FlowNode / StubNode render at these exact sizes. */
export const NODE_WIDTH = 224;
export const NODE_HEIGHT = 72;
export const STUB_WIDTH = 108;
export const STUB_HEIGHT = 34;

export const SUMMARY_WIDTH = 220;
export const SUMMARY_HEIGHT = 56;
/** File and folder nodes of the structural views. */
export const FILE_WIDTH = 224;
export const FILE_HEIGHT = 72;
/** Room above a group's members for its header. */
export const GROUP_HEADER = 32;

/** Extra handles of nodes with `sideHandles`, for edges that do not run left to right. */
export const IN_RIGHT = "in-right";
export const OUT_LEFT = "out-left";
