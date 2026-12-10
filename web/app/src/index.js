export const name = "app";
export { createKcpClient, validateEndpoint } from "./kcp-client.js";
export { claimWorkspace, startWorkspace, TAB_REUSE_UNSUPPORTED, TAB_REUSE_CLOSE_LIMIT } from "./tab-reuse.js";
export { createProjection } from "./projection.js";
export { bootClient, viewBlocks, loadCursor, STATUS_TEXT } from "./host.js";
export { mountIde } from "./ide.js";
export { TASK_STATES, activityEntries, kanbanCards, stateOf, cardTitle } from "./board.js";
export { readFileBytes, writeFileBase64, assertProjectPath, unknownWorkspaceMethod } from "./workspace.js";
export { openProject, checkPath, mountPicker, PICKER_TEXT } from "./project-picker.js";
